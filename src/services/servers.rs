use base64::{Engine, engine::general_purpose::STANDARD};
use fastnbt::Value;
use hickory_resolver::{TokioResolver, proto::rr::RData};
use serde::Deserialize;
use serde_json::Value as JsonValue;
use sha1::{Digest, Sha1};
use std::{
    borrow::Cow,
    collections::HashMap,
    fs,
    io::{Read, Write},
    net::IpAddr,
    path::Path,
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    sync::{Semaphore, mpsc::UnboundedSender},
    task::JoinSet,
};

type Compound = HashMap<String, Value>;
type Result<T> = std::result::Result<T, String>;
const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_PACKET: usize = 1024 * 1024;

fn error(code: &str, detail: impl std::fmt::Display) -> String {
    let detail = detail.to_string();
    if detail.is_empty() {
        code.to_string()
    } else {
        format!("{code}: {detail}")
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ResourcePolicy {
    #[default]
    Prompt,
    Enabled,
    Disabled,
}

#[derive(Clone, Debug)]
pub struct ServerInput {
    pub name: String,
    pub address: String,
    pub resource_policy: ResourcePolicy,
}

#[derive(Clone, Debug)]
pub struct ServerDto {
    pub index: usize,
    pub name: String,
    pub address: String,
    pub resource_policy: ResourcePolicy,
    pub has_icon: bool,
}

#[derive(Clone, Debug)]
pub struct ServerList {
    pub revision: String,
    pub servers: Vec<ServerDto>,
}

#[derive(Clone, Debug)]
pub struct ServerIcon {
    pub index: usize,
    pub icon: Option<String>,
}

#[derive(Clone, Copy, Debug)]
pub enum MoveDirection {
    Up,
    Down,
}

pub enum ServerAction {
    Add {
        server: ServerInput,
    },
    Edit {
        index: usize,
        server: ServerInput,
    },
    Delete {
        index: usize,
    },
    Move {
        index: usize,
        direction: MoveDirection,
    },
}

#[derive(Clone, Debug, Default)]
pub struct ServerStatus {
    pub online: bool,
    pub players: Option<u32>,
    pub max_players: Option<u32>,
    pub ping: Option<u64>,
    pub motd: String,
    pub version: Option<String>,
    pub icon: Option<String>,
}

#[derive(Clone, Debug)]
pub struct PingTarget {
    pub index: usize,
    pub address: String,
}

#[derive(Clone, Debug)]
pub struct ServerStatusEvent {
    pub indices: Vec<usize>,
    pub status: Option<ServerStatus>,
    pub done: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct ServerAddress {
    host: String,
    port: u16,
}

impl ServerAddress {
    fn parse(address: &str) -> Result<Self> {
        let invalid = || error("SERVERS_INVALID", "address");
        let address = address.trim();
        if address.is_empty()
            || address.len() > 1024
            || address.chars().any(|c| c.is_whitespace() || c.is_control())
        {
            return Err(invalid());
        }
        let (host, port) = if let Some(rest) = address.strip_prefix('[') {
            let (host, suffix) = rest.split_once(']').ok_or_else(invalid)?;
            let ip = host.parse::<std::net::Ipv6Addr>().map_err(|_| invalid())?;
            let port = if suffix.is_empty() {
                25565
            } else {
                suffix
                    .strip_prefix(':')
                    .ok_or_else(invalid)?
                    .parse::<u16>()
                    .map_err(|_| invalid())?
            };
            (ip.to_string(), port)
        } else if let Ok(ip) = address.parse::<IpAddr>() {
            (ip.to_string(), 25565)
        } else {
            let (host, port) = match address.split_once(':') {
                Some((host, port)) => (host, port.parse::<u16>().map_err(|_| invalid())?),
                None => (address, 25565),
            };
            if host.contains(['/', '\\', '?', '#', '@', '%', '[', ']']) || host.is_empty() {
                return Err(invalid());
            }
            let host = url::Host::parse(host).map_err(|_| invalid())?.to_string();
            (host, port)
        };
        if port == 0 || host.len() > 255 {
            return Err(invalid());
        }
        Ok(Self { host, port })
    }

    fn authority(&self) -> String {
        if self.host.contains(':') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }
}

pub fn address_valid(address: &str) -> bool {
    ServerAddress::parse(address).is_ok()
}

pub async fn resolve_launch_target(address: &str) -> Result<(String, String, u16)> {
    let parsed = ServerAddress::parse(address)?;
    let authority = parsed.authority();
    let target = resolve_target(&parsed).await;
    Ok((authority, target.host, target.port))
}

#[derive(Deserialize)]
struct ReadServers<'a> {
    #[serde(borrow)]
    servers: Vec<ReadServer<'a>>,
}

#[derive(Deserialize)]
struct ReadServer<'a> {
    #[serde(borrow)]
    name: Cow<'a, str>,
    #[serde(borrow)]
    ip: Cow<'a, str>,
    #[serde(default, borrow)]
    icon: Cow<'a, str>,
    #[serde(default, rename = "acceptTextures", deserialize_with = "read_policy")]
    resource_policy: ResourcePolicy,
}

fn read_policy<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<ResourcePolicy, D::Error> {
    Ok(match Value::deserialize(deserializer)? {
        Value::Byte(0) => ResourcePolicy::Disabled,
        Value::Byte(_) => ResourcePolicy::Enabled,
        _ => ResourcePolicy::Prompt,
    })
}

fn validate_header(bytes: &[u8]) -> Result<()> {
    if !bytes.starts_with(&[10, 0, 0]) {
        return Err(error(
            "SERVERS_READ",
            "Expected an unnamed, uncompressed NBT compound",
        ));
    }
    Ok(())
}

fn read_metadata(bytes: Option<&[u8]>) -> Result<ReadServers<'_>> {
    let Some(bytes) = bytes else {
        return Ok(ReadServers {
            servers: Vec::new(),
        });
    };
    validate_header(bytes)?;
    fastnbt::from_bytes(bytes).map_err(|e| error("SERVERS_READ", e))
}

fn read_bytes(path: &Path) -> Result<Option<Vec<u8>>> {
    let size = match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(error("SERVERS_READ", e)),
        Ok(meta) if !meta.is_file() => return Err(error("SERVERS_READ", "Not a regular file")),
        Ok(meta) => meta.len(),
    };
    if size > MAX_FILE_BYTES {
        return Err(error("SERVERS_READ", "servers.dat exceeds 16 MiB"));
    }
    let mut bytes = Vec::with_capacity(size as usize + 1);
    fs::File::open(path)
        .and_then(|f| f.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|e| error("SERVERS_READ", e))?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(error("SERVERS_READ", "servers.dat exceeds 16 MiB"));
    }
    Ok(Some(bytes))
}

fn revision(bytes: Option<&[u8]>) -> String {
    bytes
        .map(|b| STANDARD.encode(Sha1::digest(b)))
        .unwrap_or_else(|| "missing".into())
}

fn current_revision(path: &Path) -> Result<String> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok("missing".into()),
        Err(e) => return Err(error("SERVERS_READ", e)),
        Ok(meta) if !meta.is_file() || meta.len() > MAX_FILE_BYTES => {
            return Err(error("SERVERS_READ", "Invalid servers.dat"));
        }
        Ok(_) => {}
    }
    let mut input = fs::File::open(path)
        .map_err(|e| error("SERVERS_READ", e))?
        .take(MAX_FILE_BYTES + 1);
    let mut hash = Sha1::new();
    let mut buffer = [0; 32 * 1024];
    let mut total = 0u64;
    loop {
        let read = input
            .read(&mut buffer)
            .map_err(|e| error("SERVERS_READ", e))?;
        if read == 0 {
            break;
        }
        total += read as u64;
        if total > MAX_FILE_BYTES {
            return Err(error("SERVERS_READ", "servers.dat exceeds 16 MiB"));
        }
        hash.update(&buffer[..read]);
    }
    Ok(STANDARD.encode(hash.finalize()))
}

fn parse(bytes: Option<&[u8]>) -> Result<Compound> {
    let Some(bytes) = bytes else {
        return Ok(HashMap::from([("servers".into(), Value::List(Vec::new()))]));
    };
    validate_header(bytes)?;
    let root: Compound = fastnbt::from_bytes(bytes).map_err(|e| error("SERVERS_READ", e))?;
    let Some(Value::List(servers)) = root.get("servers") else {
        return Err(error("SERVERS_READ", "Missing servers list"));
    };
    for entry in servers {
        let Value::Compound(entry) = entry else {
            return Err(error("SERVERS_READ", "Invalid server entry"));
        };
        for key in ["name", "ip"] {
            if !matches!(entry.get(key), Some(Value::String(_))) {
                return Err(error("SERVERS_READ", format!("Invalid server {key}")));
            }
        }
    }
    Ok(root)
}

fn icon_url(encoded: &str) -> Option<String> {
    let encoded = encoded
        .strip_prefix("data:image/png;base64,")
        .unwrap_or(encoded);
    if encoded.len() > 88_000 {
        return None;
    }
    let bytes = STANDARD.decode(encoded).ok()?;
    if bytes.len() > 64 * 1024 {
        return None;
    }
    let reader =
        image::ImageReader::with_format(std::io::Cursor::new(&bytes), image::ImageFormat::Png);
    let (w, h) = reader.into_dimensions().ok()?;
    if w == 0 || h == 0 || w > 64 || h > 64 {
        return None;
    }
    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).ok()?;
    Some(format!("data:image/png;base64,{encoded}"))
}

fn snapshot(root: &Compound, revision: String) -> Result<ServerList> {
    let Some(Value::List(entries)) = root.get("servers") else {
        return Err(error("SERVERS_READ", "Missing servers list"));
    };
    let servers = entries
        .iter()
        .enumerate()
        .map(|(index, value)| {
            let Value::Compound(entry) = value else {
                return Err(error("SERVERS_READ", "Invalid server entry"));
            };
            let text = |key: &str| match entry.get(key) {
                Some(Value::String(s)) => s.as_str(),
                _ => "",
            };
            Ok(ServerDto {
                index,
                name: text("name").into(),
                address: text("ip").into(),
                resource_policy: match entry.get("acceptTextures") {
                    Some(Value::Byte(0)) => ResourcePolicy::Disabled,
                    Some(Value::Byte(_)) => ResourcePolicy::Enabled,
                    _ => ResourcePolicy::Prompt,
                },
                has_icon: !text("icon").is_empty(),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(ServerList { revision, servers })
}

pub fn list(instance_dir: &Path) -> Result<ServerList> {
    let bytes = read_bytes(&instance_dir.join("servers.dat"))?;
    let metadata = read_metadata(bytes.as_deref())?;
    let servers = metadata
        .servers
        .into_iter()
        .enumerate()
        .map(|(index, entry)| ServerDto {
            index,
            name: entry.name.into_owned(),
            address: entry.ip.into_owned(),
            resource_policy: entry.resource_policy,
            has_icon: !entry.icon.is_empty(),
        })
        .collect();
    Ok(ServerList {
        revision: revision(bytes.as_deref()),
        servers,
    })
}

pub fn icons(
    instance_dir: &Path,
    expected_revision: &str,
    mut indices: Vec<usize>,
) -> Result<Vec<ServerIcon>> {
    if indices.len() > 51 {
        return Err(error("SERVERS_INVALID", "Too many icons requested"));
    }
    indices.sort_unstable();
    indices.dedup();
    if indices.is_empty() {
        return Ok(Vec::new());
    }
    let bytes = read_bytes(&instance_dir.join("servers.dat"))?;
    if revision(bytes.as_deref()) != expected_revision {
        return Err(error("SERVERS_CONFLICT", ""));
    }
    let metadata = read_metadata(bytes.as_deref())?;
    indices
        .into_iter()
        .map(|index| {
            let server = metadata
                .servers
                .get(index)
                .ok_or_else(|| error("SERVERS_CONFLICT", ""))?;
            Ok(ServerIcon {
                index,
                icon: icon_url(&server.icon),
            })
        })
        .collect()
}

fn set_fields(entry: &mut Compound, input: ServerInput) -> Result<()> {
    let name = input.name.trim();
    if name.is_empty() || name.len() > 1024 || name.chars().any(char::is_control) {
        return Err(error("SERVERS_INVALID", "name"));
    }
    let address = input.address.trim();
    ServerAddress::parse(address).map_err(|_| error("SERVERS_INVALID", "address"))?;
    if !matches!(entry.get("ip"), Some(Value::String(old)) if old == address) {
        entry.remove("icon");
    }
    entry.insert("name".into(), Value::String(name.into()));
    entry.insert("ip".into(), Value::String(address.into()));
    match input.resource_policy {
        ResourcePolicy::Prompt => {
            entry.remove("acceptTextures");
        }
        ResourcePolicy::Enabled => {
            entry.insert("acceptTextures".into(), Value::Byte(1));
        }
        ResourcePolicy::Disabled => {
            entry.insert("acceptTextures".into(), Value::Byte(0));
        }
    }
    Ok(())
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| error("SERVERS_WRITE", "Invalid path"))?;
    let mut file =
        tempfile::NamedTempFile::new_in(parent).map_err(|e| error("SERVERS_WRITE", e))?;
    file.write_all(bytes)
        .and_then(|()| file.as_file().sync_all())
        .map_err(|e| error("SERVERS_WRITE", e))?;
    file.persist(path).map_err(|e| error("SERVERS_WRITE", e))?;
    Ok(())
}

pub fn apply(
    instance_dir: &Path,
    expected_revision: &str,
    action: ServerAction,
) -> Result<ServerList> {
    let path = instance_dir.join("servers.dat");
    let bytes = read_bytes(&path)?;
    if revision(bytes.as_deref()) != expected_revision {
        return Err(error("SERVERS_CONFLICT", ""));
    }
    let mut root = parse(bytes.as_deref())?;
    let Some(Value::List(entries)) = root.get_mut("servers") else {
        return Err(error("SERVERS_READ", "Missing servers list"));
    };
    match action {
        ServerAction::Add { server } => {
            let mut entry = Compound::new();
            set_fields(&mut entry, server)?;
            entries.push(Value::Compound(entry));
        }
        ServerAction::Edit { index, server } => {
            let Some(Value::Compound(entry)) = entries.get_mut(index) else {
                return Err(error("SERVERS_CONFLICT", ""));
            };
            set_fields(entry, server)?;
        }
        ServerAction::Delete { index } => {
            if index >= entries.len() {
                return Err(error("SERVERS_CONFLICT", ""));
            }
            entries.remove(index);
        }
        ServerAction::Move { index, direction } => {
            let other = match direction {
                MoveDirection::Up => index.checked_sub(1),
                MoveDirection::Down => index.checked_add(1),
            };
            let Some(other) = other.filter(|&other| other < entries.len() && index < entries.len())
            else {
                return Err(error("SERVERS_CONFLICT", ""));
            };
            entries.swap(index, other);
        }
    }
    let out = fastnbt::to_bytes(&root).map_err(|e| error("SERVERS_WRITE", e))?;
    if out.len() as u64 > MAX_FILE_BYTES {
        return Err(error("SERVERS_WRITE", "servers.dat exceeds 16 MiB"));
    }
    if current_revision(&path)? != expected_revision {
        return Err(error("SERVERS_CONFLICT", ""));
    }
    if let Some(bytes) = bytes {
        atomic_write(&instance_dir.join("servers.dat_old"), &bytes)?;
    }
    atomic_write(&path, &out)?;
    snapshot(&root, revision(Some(&out)))
}

async fn resolve_target(address: &ServerAddress) -> ServerAddress {
    if address.port != 25565 || address.host.parse::<IpAddr>().is_ok() {
        return address.clone();
    }
    static RESOLVER: OnceLock<Option<TokioResolver>> = OnceLock::new();
    let resolver = RESOLVER.get_or_init(|| {
        TokioResolver::builder_tokio().ok().and_then(|mut b| {
            b.options_mut().cache_size = 32;
            b.options_mut().num_concurrent_reqs = 1;
            b.options_mut().preserve_intermediates = false;
            b.build().ok()
        })
    });
    if let Some(resolver) = resolver
        && let Ok(Ok(records)) = tokio::time::timeout(
            Duration::from_secs(2),
            resolver.srv_lookup(format!("_minecraft._tcp.{}", address.host)),
        )
        .await
    {
        let records: Vec<_> = records
            .answers()
            .iter()
            .filter_map(|record| match &record.data {
                RData::SRV(srv) => Some(srv),
                _ => None,
            })
            .collect();
        let min_priority = records.iter().map(|r| r.priority).min();
        let records: Vec<_> = records
            .into_iter()
            .filter(|r| Some(r.priority) == min_priority && r.port != 0 && !r.target.is_root())
            .collect();
        let sum: u64 = records.iter().map(|r| u64::from(r.weight)).sum();
        let random = uuid::Uuid::new_v4().as_u128() as u64;
        let mut choice = if sum > 0 { random % sum } else { 0 };
        let selected = if sum == 0 {
            records
                .get((random as usize) % records.len().max(1))
                .copied()
        } else {
            records.iter().copied().find(|r| {
                let weight = u64::from(r.weight);
                if choice < weight {
                    true
                } else {
                    choice -= weight;
                    false
                }
            })
        };
        if let Some(record) = selected {
            return ServerAddress {
                host: record.target.to_utf8().trim_end_matches('.').into(),
                port: record.port,
            };
        }
    }
    address.clone()
}

struct QueryGroup {
    address: Option<ServerAddress>,
    indices: Vec<usize>,
}

fn group_targets(targets: Vec<PingTarget>) -> Vec<QueryGroup> {
    let mut addresses: HashMap<ServerAddress, usize> = HashMap::new();
    let mut groups: Vec<QueryGroup> = Vec::new();
    for target in targets {
        let address = ServerAddress::parse(&target.address).ok();
        if let Some(address) = &address
            && let Some(&group) = addresses.get(address)
        {
            groups[group].indices.push(target.index);
            continue;
        }
        if let Some(address) = &address {
            addresses.insert(address.clone(), groups.len());
        }
        groups.push(QueryGroup {
            address,
            indices: vec![target.index],
        });
    }
    groups
}

pub async fn ping(targets: Vec<PingTarget>, tx: UnboundedSender<ServerStatusEvent>) {
    let slots = Arc::new(Semaphore::new(2));
    let mut tasks = JoinSet::new();
    for group in group_targets(targets) {
        let slots = slots.clone();
        let tx = tx.clone();
        tasks.spawn(async move {
            let status = match (slots.acquire().await, group.address) {
                (Ok(_slot), Some(address)) => query(&address).await,
                _ => ServerStatus::default(),
            };
            let _ = tx.send(ServerStatusEvent {
                indices: group.indices,
                status: Some(status),
                done: false,
            });
        });
    }
    while tasks.join_next().await.is_some() {}
    let _ = tx.send(ServerStatusEvent {
        indices: Vec::new(),
        status: None,
        done: true,
    });
}

async fn query(address: &ServerAddress) -> ServerStatus {
    tokio::time::timeout(Duration::from_secs(5), async {
        let target = resolve_target(address).await;
        let mut socket = TcpStream::connect((target.host.as_str(), target.port)).await?;
        socket.set_nodelay(true)?;
        exchange(&mut socket, address).await
    })
    .await
    .ok()
    .and_then(std::result::Result::ok)
    .unwrap_or_default()
}

fn invalid_packet() -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        "Invalid Minecraft status packet",
    )
}

fn put_varint(out: &mut Vec<u8>, mut value: u32) {
    loop {
        let mut byte = (value & 127) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 128;
        }
        out.push(byte);
        if value == 0 {
            break;
        }
    }
}

async fn read_varint(input: &mut (impl AsyncReadExt + Unpin)) -> std::io::Result<u32> {
    let mut result = 0;
    for shift in (0..35).step_by(7) {
        let byte = input.read_u8().await?;
        if shift == 28 && byte > 7 {
            return Err(invalid_packet());
        }
        result |= u32::from(byte & 127) << shift;
        if byte & 128 == 0 {
            return Ok(result);
        }
    }
    Err(invalid_packet())
}

async fn read_packet(input: &mut TcpStream) -> std::io::Result<Vec<u8>> {
    let length = read_varint(input).await? as usize;
    if length == 0 || length > MAX_PACKET {
        return Err(invalid_packet());
    }
    let mut bytes = vec![0; length];
    input.read_exact(&mut bytes).await?;
    Ok(bytes)
}

async fn send_packet(socket: &mut TcpStream, data: &[u8]) -> std::io::Result<()> {
    if data.len() <= 507 {
        let mut frame = [0u8; 512];
        let mut length = data.len();
        let mut offset = 0;
        loop {
            frame[offset] = (length & 127) as u8;
            length >>= 7;
            if length != 0 {
                frame[offset] |= 128;
            }
            offset += 1;
            if length == 0 {
                break;
            }
        }
        frame[offset..offset + data.len()].copy_from_slice(data);
        return socket.write_all(&frame[..offset + data.len()]).await;
    }
    let mut frame = Vec::with_capacity(data.len() + 5);
    put_varint(&mut frame, data.len() as u32);
    frame.extend_from_slice(data);
    socket.write_all(&frame).await
}

fn description(value: &JsonValue) -> String {
    fn walk(value: &JsonValue, out: &mut String, depth: usize) {
        if depth > 32 || out.len() >= 4096 {
            return;
        }
        match value {
            JsonValue::String(s) => {
                for c in s.chars() {
                    if out.len() + c.len_utf8() > 4096 {
                        break;
                    }
                    out.push(c);
                }
            }
            JsonValue::Array(a) => {
                for item in a {
                    if out.len() >= 4096 {
                        break;
                    }
                    walk(item, out, depth + 1);
                }
            }
            JsonValue::Object(o) => {
                if let Some(text) = o.get("text").or_else(|| o.get("translate")) {
                    walk(text, out, depth + 1);
                }
                if let Some(extra) = o.get("extra") {
                    walk(extra, out, depth + 1);
                }
            }
            _ => {}
        }
    }
    let mut out = String::new();
    walk(value, &mut out, 0);
    let mut skip = false;
    out.retain(|c| {
        if skip {
            skip = false;
            return false;
        }
        if c == '§' {
            skip = true;
            return false;
        }
        !c.is_control() || c == '\n'
    });
    out
}

#[derive(Default, Deserialize)]
struct Players {
    #[serde(default, deserialize_with = "optional_count")]
    online: Option<u32>,
    #[serde(default, deserialize_with = "optional_count")]
    max: Option<u32>,
}

fn optional_count<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<u32>, D::Error> {
    Ok(JsonValue::deserialize(deserializer)?
        .as_u64()
        .and_then(|n| u32::try_from(n).ok()))
}

#[derive(Deserialize)]
#[serde(transparent)]
struct BorrowedText<'a>(#[serde(borrow)] Cow<'a, str>);

#[derive(Default, Deserialize)]
struct StatusVersion<'a> {
    #[serde(default, borrow)]
    name: Option<BorrowedText<'a>>,
}

#[derive(Deserialize)]
struct StatusResponse<'a> {
    #[serde(default)]
    description: JsonValue,
    #[serde(default)]
    players: Option<Players>,
    #[serde(default, borrow)]
    version: Option<StatusVersion<'a>>,
    #[serde(default, borrow)]
    favicon: Option<BorrowedText<'a>>,
}

fn parse_status(input: &[u8]) -> std::io::Result<ServerStatus> {
    let json: StatusResponse<'_> = serde_json::from_slice(input).map_err(|_| invalid_packet())?;
    let players = json.players.unwrap_or_default();
    Ok(ServerStatus {
        online: true,
        players: players.online,
        max_players: players.max,
        ping: None,
        motd: description(&json.description),
        version: json
            .version
            .and_then(|v| v.name)
            .map(|name| name.0.chars().take(256).collect()),
        icon: json.favicon.and_then(|icon| {
            icon.0
                .strip_prefix("data:image/png;base64,")
                .and_then(icon_url)
        }),
    })
}

async fn exchange(
    socket: &mut TcpStream,
    address: &ServerAddress,
) -> std::io::Result<ServerStatus> {
    let mut handshake = Vec::with_capacity(address.host.len() + 10);
    handshake.push(0);
    put_varint(&mut handshake, 47);
    put_varint(&mut handshake, address.host.len() as u32);
    handshake.extend_from_slice(address.host.as_bytes());
    handshake.extend_from_slice(&address.port.to_be_bytes());
    handshake.push(1);
    send_packet(socket, &handshake).await?;
    drop(handshake);
    socket.write_all(&[1, 0]).await?;
    let mut status = {
        let packet = read_packet(socket).await?;
        let mut input = packet.as_slice();
        if read_varint(&mut input).await? != 0 {
            return Err(invalid_packet());
        }
        let length = read_varint(&mut input).await? as usize;
        if length != input.len() {
            return Err(invalid_packet());
        }
        parse_status(input)?
    };
    let nonce = (uuid::Uuid::new_v4().as_u128() as u64).to_be_bytes();
    let mut ping = [0u8; 10];
    ping[0] = 9;
    ping[1] = 1;
    ping[2..].copy_from_slice(&nonce);
    let start = Instant::now();
    socket.write_all(&ping).await?;
    if read_varint(socket).await? != 9 {
        return Err(invalid_packet());
    }
    let mut pong = [0u8; 9];
    socket.read_exact(&mut pong).await?;
    if pong != ping[1..] {
        return Err(invalid_packet());
    }
    status.ping = Some(start.elapsed().as_millis() as u64);
    Ok(status)
}
