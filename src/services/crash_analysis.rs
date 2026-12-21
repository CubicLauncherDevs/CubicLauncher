//! Análisis de crashes para la ventana de logs: mismas reglas que el motor
//! de diagnóstico de Tauri, sobre fuentes nativas (crash reports, anillo de
//! la sesión y cola de `latest.log`/`debug.log`).

use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_LINES: usize = 20_000;
const CONTEXT_MAX_LINES: usize = 500;
const DESCRIPTION_MAX_LINES: usize = 100;
const EVIDENCE_MAX_CHARS: usize = 240;
const EVIDENCE_MAX_PER_FINDING: usize = 3;
const LOG_TAIL_BYTES: u64 = 512 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CrashSeverity {
    Info,
    Warning,
    Error,
}

impl CrashSeverity {
    pub fn name(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Info => "info",
        }
    }

    pub fn rank(self) -> u8 {
        match self {
            Self::Error => 0,
            Self::Warning => 1,
            Self::Info => 2,
        }
    }
}

#[derive(Clone, Debug)]
pub struct CrashEvidence {
    pub line: u32,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct CrashFinding {
    pub code: String,
    pub severity: CrashSeverity,
    pub params: BTreeMap<String, String>,
    pub evidence: Vec<CrashEvidence>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Needle {
    All(&'static [&'static str]),
    Any(&'static [&'static str]),
}

/// Formato del arranque. Separa causas que comparten firma: el `NoSuchMethodError`
/// de un mod sin actualizar y el de un shader sin actualizar son el mismo texto.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Loader {
    #[default]
    Unknown,
    Vanilla,
    Fabric,
    Forge,
    NeoForge,
}

impl Loader {
    fn detect(lowered: &[String]) -> Self {
        // Los mods se cargan antes que el mundo: basta con mirar el arranque para
        // no confundir un `forge` mencionado por un mod con el cargador real.
        let head = &lowered[..lowered.len().min(1_500)];
        let has = |phrases: &[&str]| {
            head.iter()
                .any(|line| phrases.iter().any(|phrase| line.contains(phrase)))
        };

        if has(&[
            "--launchtarget neoforgedclient",
            "neoforge version",
            "neoforged",
        ]) {
            Self::NeoForge
        } else if has(&[
            "--fml.forgeversion",
            "forgemodloader",
            "forge mod loader version",
        ]) {
            Self::Forge
        } else if has(&["fabric-loader", "fabric loader version", "--fabric."]) {
            Self::Fabric
        } else if has(&[
            "[main/info]: setting user:",
            "backend library: lwjgl",
            "loading for game",
        ]) {
            Self::Vanilla
        } else {
            Self::Unknown
        }
    }

    fn is_modded(self) -> bool {
        matches!(self, Self::Fabric | Self::Forge | Self::NeoForge)
    }
}

/// Contexto que cambia cómo se lee un hallazgo. El texto del log lo controlan
/// mods y packs de recursos, así que una causa ajena al juego puede coincidir
/// con la evidencia de otra: estas señales descartan el falso positivo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ContextSignal {
    ExternalAssets,
    ErrorHandlerMod,
    GraphicsLibraryLoad,
}

impl ContextSignal {
    fn detect(self, lowered: &[String]) -> bool {
        match self {
            Self::ExternalAssets => {
                const DIVERGENCES: &[&str] = &[
                    "resourcepacks",
                    "shaderpacks",
                    "texturepacks",
                    "mods/",
                    "config/",
                ];
                const READS: &[&str] = &[
                    "couldn't read",
                    "could not read",
                    "failed to read",
                    "unable to read",
                    "not a valid ",
                    "malformed ",
                ];
                lowered.iter().any(|line| {
                    DIVERGENCES.iter().any(|path| line.contains(path))
                        && READS.iter().any(|read| line.contains(read))
                })
            }
            Self::ErrorHandlerMod => lowered.iter().any(|line| line.contains("[errorhandler]")),
            Self::GraphicsLibraryLoad => lowered.iter().any(|line| {
                const ERRORS: &[&str] = &[
                    "stack parse error",
                    "couldn't parse stack",
                    "could not parse stack",
                ];
                line.contains("unsatisfiedlinkerror")
                    && line.contains("native lwjgl")
                    && ERRORS.iter().any(|error| line.contains(error))
            }),
        }
    }
}

/// Una regla solo cuenta si el formato del arranque es uno de los suyos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Loaders {
    Any,
    Modded,
    Plain,
}

impl Loaders {
    fn allows(self, loader: Loader) -> bool {
        match self {
            Self::Any => true,
            Self::Modded => loader != Loader::Vanilla,
            Self::Plain => !loader.is_modded(),
        }
    }
}

struct Rule {
    code: &'static str,
    severity: CrashSeverity,
    needles: &'static [Needle],
    loaders: Loaders,
    suppressed_by: &'static [ContextSignal],
}

const RULES: &[Rule] = &[
    Rule {
        code: "java_unsupported_class",
        severity: CrashSeverity::Error,
        needles: &[Needle::Any(&[
            "unsupportedclassversionerror",
            "compiled by a more recent version",
        ])],
        loaders: Loaders::Any,
        suppressed_by: &[],
    },
    Rule {
        code: "java_heap_too_big",
        severity: CrashSeverity::Error,
        needles: &[Needle::Any(&[
            "insufficient space for",
            "could not reserve enough space",
            "could not allocate enough space",
            "invalid maximum heap size",
            "invalid initial heap size",
        ])],
        loaders: Loaders::Any,
        suppressed_by: &[],
    },
    Rule {
        code: "memory_out_of_memory",
        severity: CrashSeverity::Error,
        needles: &[Needle::Any(&[
            "outofmemoryerror",
            "java heap space",
            "insufficient memory",
            "gc overhead limit exceeded",
        ])],
        loaders: Loaders::Any,
        suppressed_by: &[],
    },
    Rule {
        code: "java_missing_main",
        severity: CrashSeverity::Error,
        needles: &[Needle::Any(&[
            "could not find or load main class",
            "java_home",
            "error: could not open",
        ])],
        loaders: Loaders::Any,
        suppressed_by: &[],
    },
    Rule {
        code: "mods_mixin_failed",
        severity: CrashSeverity::Error,
        needles: &[Needle::Any(&[
            "mixin apply failed",
            "mixintransformererror",
            "mixin.invalid",
        ])],
        loaders: Loaders::Plain,
        suppressed_by: &[],
    },
    Rule {
        code: "mods_duplicate",
        severity: CrashSeverity::Error,
        needles: &[Needle::Any(&["duplicate mods:", "found duplicate mod"])],
        loaders: Loaders::Any,
        suppressed_by: &[],
    },
    Rule {
        code: "mods_missing_dependency",
        severity: CrashSeverity::Error,
        needles: &[
            Needle::Any(&[
                "missing or unsupported mandatory dependencies",
                "mandatory dependency",
            ]),
            Needle::All(&["mod file", "requires", "currently missing"]),
        ],
        loaders: Loaders::Any,
        suppressed_by: &[],
    },
    Rule {
        code: "mods_incompatible",
        severity: CrashSeverity::Error,
        needles: &[Needle::Any(&[
            "nosuchmethoderror",
            "noclassdeffounderror",
            "incompatible mod set",
            "no functional mod set",
        ])],
        loaders: Loaders::Any,
        suppressed_by: &[ContextSignal::ErrorHandlerMod],
    },
    Rule {
        code: "mods_outdated",
        severity: CrashSeverity::Error,
        needles: &[
            Needle::All(&["fabric", "requires version"]),
            Needle::All(&["incompatible", "of mod "]),
            Needle::Any(&[
                "mod resolution failed",
                "trying to apply mixin",
                "mixin apply failed",
            ]),
        ],
        loaders: Loaders::Modded,
        suppressed_by: &[],
    },
    Rule {
        code: "mods_registry",
        severity: CrashSeverity::Error,
        needles: &[Needle::Any(&[
            "failure during registry",
            "failed to create registry entry",
            "errors during the loading of a registry",
            "could not parse recipe",
            "failed to parse recipe",
        ])],
        loaders: Loaders::Any,
        suppressed_by: &[],
    },
    Rule {
        code: "java_missing_native_lib",
        severity: CrashSeverity::Error,
        needles: &[
            Needle::All(&["unsatisfiedlinkerror", "libawt"]),
            Needle::All(&["unsatisfiedlinkerror", "libxtst"]),
            Needle::All(&["unsatisfiedlinkerror", "libxrender"]),
        ],
        loaders: Loaders::Any,
        suppressed_by: &[ContextSignal::GraphicsLibraryLoad],
    },
    Rule {
        code: "graphics_native_failed",
        severity: CrashSeverity::Error,
        needles: &[
            Needle::All(&["unsatisfiedlinkerror", "java.library.path"]),
            Needle::Any(&[
                "can't load library",
                "can't find dependent libraries",
                "no se puede abrir el fichero del objeto compartido",
                "cannot open shared object",
                "is not a valid win32 application",
            ]),
        ],
        loaders: Loaders::Any,
        suppressed_by: &[ContextSignal::GraphicsLibraryLoad],
    },
    Rule {
        code: "graphics_opengl",
        severity: CrashSeverity::Error,
        needles: &[Needle::Any(&[
            "glfw error",
            "pixel format not accelerated",
            "failed to create window",
            "opengl 3.2",
        ])],
        loaders: Loaders::Any,
        suppressed_by: &[],
    },
    Rule {
        code: "graphics_xrandr_missing",
        severity: CrashSeverity::Error,
        needles: &[Needle::Any(&[
            "linuxdisplay.getavailabledisplaymodes",
            "exception in xrandr.populate()",
        ])],
        loaders: Loaders::Any,
        suppressed_by: &[],
    },
    Rule {
        code: "graphics_shader_pack",
        severity: CrashSeverity::Warning,
        needles: &[Needle::Any(&[
            "shaderpack",
            "shader pack",
            "shaders/",
            "invalid shader",
            "shader compilation failed",
            "failed to compile shader",
        ])],
        loaders: Loaders::Modded,
        suppressed_by: &[],
    },
    Rule {
        code: "network_download",
        severity: CrashSeverity::Warning,
        needles: &[Needle::Any(&[
            "failed to download",
            "unknownhostexception",
            "connection reset",
            "connection refused",
        ])],
        loaders: Loaders::Any,
        suppressed_by: &[],
    },
    Rule {
        code: "world_corrupt",
        severity: CrashSeverity::Error,
        needles: &[
            Needle::All(&["level.dat", "corrupt"]),
            Needle::All(&["chunk file", "corrupt"]),
        ],
        loaders: Loaders::Any,
        suppressed_by: &[ContextSignal::ExternalAssets],
    },
    Rule {
        code: "content_pack_invalid",
        severity: CrashSeverity::Warning,
        needles: &[Needle::Any(&[
            "failed to load datapacks",
            "couldn't load datapacks",
            "errors in currently selected datapacks",
            "non-fatal errors in packages",
            "couldn't read",
            "could not read",
            "failed to read",
            "unable to read",
            "not a valid ",
            "malformed ",
            "pack.mcmeta",
        ])],
        loaders: Loaders::Any,
        suppressed_by: &[],
    },
    Rule {
        code: "auth_session",
        severity: CrashSeverity::Error,
        needles: &[Needle::Any(&[
            "invalid session",
            "failed to verify username",
            "user not authenticated",
        ])],
        loaders: Loaders::Any,
        suppressed_by: &[],
    },
    Rule {
        code: "auth_skin",
        severity: CrashSeverity::Warning,
        needles: &[Needle::Any(&[
            "couldn't fetch profile properties",
            "could not fetch profile properties",
            "failed to fetch profile properties",
            "failed to get profile",
            "textures.minecraft.net",
        ])],
        loaders: Loaders::Any,
        suppressed_by: &[],
    },
    Rule {
        code: "mods_sodium_graphics",
        severity: CrashSeverity::Error,
        needles: &[Needle::Any(&[
            "sodium",
            "embeddium",
            "iris",
            "oculus",
            "optifine",
        ])],
        loaders: Loaders::Plain,
        suppressed_by: &[],
    },
];

fn matches(needle: &Needle, line: &str) -> bool {
    match needle {
        Needle::All(phrases) => phrases.iter().all(|phrase| line.contains(phrase)),
        Needle::Any(phrases) => phrases.iter().any(|phrase| line.contains(phrase)),
    }
}

fn excerpt(line: &str) -> String {
    let trimmed = line.trim();
    if trimmed.chars().count() <= EVIDENCE_MAX_CHARS {
        return trimmed.to_string();
    }
    let mut out: String = trimmed.chars().take(EVIDENCE_MAX_CHARS).collect();
    out.push('…');
    out
}

pub fn analyze_lines(lines: &[&str]) -> Vec<CrashFinding> {
    let lowered: Vec<String> = lines.iter().map(|line| line.to_lowercase()).collect();
    let loader = Loader::detect(&lowered);
    let mut signals: Vec<ContextSignal> = Vec::new();
    for rule in RULES {
        for signal in rule.suppressed_by {
            if !signals.contains(signal) && signal.detect(&lowered) {
                signals.push(*signal);
            }
        }
    }
    let mut findings: Vec<CrashFinding> = Vec::new();
    for rule in RULES {
        if !rule.loaders.allows(loader)
            || signals
                .iter()
                .any(|signal| rule.suppressed_by.contains(signal))
        {
            continue;
        }
        let mut evidence = Vec::new();
        for (index, line) in lowered.iter().enumerate() {
            if evidence.len() >= EVIDENCE_MAX_PER_FINDING {
                break;
            }
            if rule.needles.iter().any(|needle| matches(needle, line)) {
                evidence.push(CrashEvidence {
                    line: u32::try_from(index + 1).unwrap_or(u32::MAX),
                    text: excerpt(lines[index]),
                });
            }
        }
        if evidence.is_empty() {
            continue;
        }
        findings.push(CrashFinding {
            code: rule.code.to_string(),
            severity: rule.severity,
            params: BTreeMap::new(),
            evidence,
        });
    }
    // Una incompatibilidad genérica no aporta si ya hay una causa concreta.
    let has_specific_mods_cause = findings.iter().any(|finding| {
        matches!(
            finding.code.as_str(),
            "mods_outdated" | "mods_mixin_failed" | "mods_duplicate" | "mods_missing_dependency"
        )
    });
    if has_specific_mods_cause {
        findings.retain(|finding| finding.code != "mods_incompatible");
    }
    findings.sort_by(|a, b| a.severity.cmp(&b.severity).then(a.code.cmp(&b.code)));
    findings
}

pub fn unknown_finding(description: Option<&str>) -> Option<CrashFinding> {
    let description = description?;
    let mut params = BTreeMap::new();
    params.insert("description".to_string(), description.to_string());
    Some(CrashFinding {
        code: "unknown".to_string(),
        severity: CrashSeverity::Info,
        params,
        evidence: Vec::new(),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrashSource {
    CrashReport,
    Ring,
    LatestLog,
}

impl CrashSource {
    pub fn label_key(self) -> &'static str {
        match self {
            Self::CrashReport => "diagnostics.crash.source.crash_report",
            Self::Ring => "diagnostics.crash.source.ring",
            Self::LatestLog => "diagnostics.crash.source.latest_log",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct CrashContext {
    pub description: Option<String>,
    pub minecraft_version: Option<String>,
    pub java_version: Option<String>,
    pub exit_code: Option<i32>,
    pub loader: Option<String>,
}

#[derive(Clone, Debug)]
pub struct CrashAnalysis {
    pub source: CrashSource,
    pub report_name: Option<String>,
    pub exit_code: Option<i32>,
    pub context: CrashContext,
    pub findings: Vec<CrashFinding>,
    pub truncated: bool,
}

fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    text.chars().take(max).collect::<String>() + "…"
}

/// `lines` son la cabecera ya saneada y `search` todo el texto saneado.
fn extract_context(lines: &[&str], search: &[&str]) -> CrashContext {
    fn field(lines: &[&str], prefix: &str) -> Option<String> {
        lines.iter().find_map(|line| {
            let rest = line.trim().strip_prefix(prefix)?;
            let value = rest.trim();
            (!value.is_empty()).then(|| truncate_chars(value, 120))
        })
    }
    let head = &lines[..lines.len().min(DESCRIPTION_MAX_LINES)];
    let description = head.iter().find_map(|line| {
        let rest = line.trim().strip_prefix("Description:")?;
        let value = rest.trim();
        (!value.is_empty()).then(|| truncate_chars(value, EVIDENCE_MAX_CHARS))
    });
    let lowered: Vec<String> = search.iter().map(|line| line.to_lowercase()).collect();
    let loader = match Loader::detect(&lowered) {
        Loader::Forge => Some("Forge"),
        Loader::Fabric => Some("Fabric"),
        Loader::NeoForge => Some("NeoForge"),
        Loader::Vanilla | Loader::Unknown => None,
    }
    .map(str::to_string);

    CrashContext {
        description,
        minecraft_version: field(lines, "Minecraft Version:"),
        java_version: field(lines, "Java Version:"),
        exit_code: field(lines, "Exit Code:").and_then(|value| value.parse().ok()),
        loader,
    }
}

fn analysis_from_lines(
    lines: Vec<String>,
    truncated: bool,
    source: CrashSource,
    report_name: Option<String>,
    observed_exit_code: Option<i32>,
) -> CrashAnalysis {
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    let head = &refs[..refs.len().min(CONTEXT_MAX_LINES)];
    let mut context = extract_context(head, &refs);
    if context.exit_code.is_none() {
        context.exit_code = observed_exit_code;
    }
    let mut findings = analyze_lines(&refs);
    if findings.is_empty() && lines.iter().any(|line| !line.trim().is_empty()) {
        findings = unknown_finding(context.description.as_deref())
            .into_iter()
            .collect();
    }
    CrashAnalysis {
        source,
        report_name,
        exit_code: context.exit_code,
        context,
        findings,
        truncated,
    }
}

fn sanitize_lines(lines: &[&str]) -> Vec<String> {
    let mut sanitized: Vec<String> = lines
        .iter()
        .map(|line| super::logs::sanitize_line(line))
        .collect();
    // `clave=valor` enmascararía el código de salida, que no es un secreto.
    for line in sanitized.iter_mut() {
        let trimmed = line.trim_start();
        if let Some(value) = trimmed.strip_prefix("Exit Code:") {
            *line = format!(
                "Exit Code: {}",
                value.split_whitespace().next().unwrap_or("")
            );
        }
    }
    sanitized
}

fn regular_file(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .map(|meta| meta.file_type().is_file())
        .unwrap_or(false)
}

fn read_head(path: &Path) -> std::io::Result<(String, bool)> {
    let mut file = std::fs::File::open(path)?;
    let len = file.metadata()?.len();
    let mut buffer = Vec::with_capacity(len.min(MAX_FILE_BYTES) as usize);
    file.by_ref()
        .take(MAX_FILE_BYTES)
        .read_to_end(&mut buffer)?;
    Ok((
        String::from_utf8_lossy(&buffer).into_owned(),
        len > MAX_FILE_BYTES,
    ))
}

fn read_tail(path: &Path, bytes: u64) -> std::io::Result<(String, bool)> {
    let mut file = std::fs::File::open(path)?;
    let len = file.metadata()?.len();
    let start = len.saturating_sub(bytes);
    file.seek(SeekFrom::Start(start))?;
    let mut buffer = Vec::new();
    file.take(bytes).read_to_end(&mut buffer)?;
    let text = String::from_utf8_lossy(&buffer).into_owned();
    let text = if start > 0 {
        match text.find('\n') {
            Some(index) => text[index + 1..].to_string(),
            None => String::new(),
        }
    } else {
        text
    };
    Ok((text, start > 0))
}

fn newest_crash_report(instance_dir: &Path) -> Option<(PathBuf, String)> {
    let dir = instance_dir.join("crash-reports");
    let entries = std::fs::read_dir(&dir).ok()?;
    entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?.to_string();
            if !name.ends_with(".txt") {
                return None;
            }
            let meta = std::fs::symlink_metadata(entry.path()).ok()?;
            if !meta.file_type().is_file() {
                return None;
            }
            Some((meta.modified().ok()?, name, entry.path()))
        })
        .max_by_key(|(modified, _, _)| *modified)
        .map(|(_, name, path)| (path, name))
}

fn analyze_newest_report(instance_dir: &Path) -> Option<CrashAnalysis> {
    let (path, name) = newest_crash_report(instance_dir)?;
    let (text, file_truncated) = read_head(&path).ok()?;
    let raw: Vec<&str> = text.lines().collect();
    let truncated = file_truncated || raw.len() > MAX_LINES;
    let kept = &raw[..raw.len().min(MAX_LINES)];
    let lines = sanitize_lines(kept);
    Some(analysis_from_lines(
        lines,
        truncated,
        CrashSource::CrashReport,
        Some(name),
        None,
    ))
}

fn analyze_log_tail(instance_dir: &Path, name: &str) -> Option<CrashAnalysis> {
    let path = instance_dir.join("logs").join(name);
    if !regular_file(&path) {
        return None;
    }
    let (text, truncated) = read_tail(&path, LOG_TAIL_BYTES).ok()?;
    let raw: Vec<&str> = text.lines().collect();
    let kept = &raw[..raw.len().min(MAX_LINES)];
    let lines = sanitize_lines(kept);
    Some(analysis_from_lines(
        lines,
        truncated,
        CrashSource::LatestLog,
        None,
        None,
    ))
}

/// Prioridad: crash report más reciente > anillo de la sesión > cola de
/// `latest.log`/`debug.log`. Pensado para correr en un hilo de fondo.
pub fn analyze(instance_id: &str, instance_dir: &Path) -> CrashAnalysis {
    if let Some(analysis) = analyze_newest_report(instance_dir) {
        return analysis;
    }
    let ring = super::logs::snapshot(instance_id);
    if !ring.is_empty() {
        let lines: Vec<String> = ring.iter().map(|line| line.text.to_string()).collect();
        return analysis_from_lines(lines, false, CrashSource::Ring, None, None);
    }
    for name in ["latest.log", "debug.log"] {
        if let Some(analysis) = analyze_log_tail(instance_dir, name) {
            return analysis;
        }
    }
    analysis_from_lines(Vec::new(), false, CrashSource::LatestLog, None, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needles_are_lowercase() {
        assert!(RULES.iter().all(|rule| rule.needles.iter().all(|needle| {
            let phrases = match needle {
                Needle::All(phrases) | Needle::Any(phrases) => phrases,
            };
            phrases
                .iter()
                .all(|phrase| phrase.chars().all(|c| !c.is_ascii_uppercase()))
        })));
    }

    #[test]
    fn detects_out_of_memory_with_evidence() {
        let lines = [
            "[main/INFO]: cargando",
            "java.lang.OutOfMemoryError: Java heap space",
        ];
        let findings = analyze_lines(&lines);
        let finding = findings
            .iter()
            .find(|finding| finding.code == "memory_out_of_memory")
            .expect("debe detectar el OOM");
        assert_eq!(finding.severity, CrashSeverity::Error);
        assert_eq!(finding.evidence.len(), 1);
        assert_eq!(finding.evidence[0].line, 2);
    }

    #[test]
    fn specific_mods_cause_suppresses_generic_incompatible() {
        let lines = [
            "mixin apply failed for mod x",
            "java.lang.NoSuchMethodError: foo",
        ];
        let findings = analyze_lines(&lines);
        assert!(findings.iter().any(|f| f.code == "mods_mixin_failed"));
        assert!(!findings.iter().any(|f| f.code == "mods_incompatible"));
    }

    #[test]
    fn loader_detection_uses_boot_head() {
        let lowered: Vec<String> = vec![
            "loading fabric loader version 0.16".to_string(),
            "forge".to_string(),
        ];
        assert_eq!(Loader::detect(&lowered), Loader::Fabric);
    }

    #[test]
    fn context_extracts_header_fields() {
        let lines = vec![
            "---- Minecraft Crash Report ----",
            "Description: Rendering ticking",
            "java.lang.OutOfMemoryError: Java heap space",
            "Minecraft Version: 1.21.1",
            "Java Version: 21.0.3",
            "Exit Code: -1",
        ];
        let refs: Vec<&str> = lines.clone();
        let context = extract_context(&refs[..CONTEXT_MAX_LINES.min(refs.len())], &refs);
        assert_eq!(context.description.as_deref(), Some("Rendering ticking"));
        assert_eq!(context.minecraft_version.as_deref(), Some("1.21.1"));
        assert_eq!(context.java_version.as_deref(), Some("21.0.3"));
        assert_eq!(context.exit_code, Some(-1));
    }
}
