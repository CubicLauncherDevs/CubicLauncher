use std::ffi::OsStr;

/// Returns the instance id passed by a generated shortcut, if any.
pub fn launch_instance_id<I, S>(args: I) -> Option<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut args = args.into_iter().skip(1);
    while let Some(arg) = args.next() {
        let arg = arg.as_ref().to_string_lossy();
        if arg == "--launch" {
            return args
                .next()
                .map(|value| value.as_ref().to_string_lossy().to_string())
                .filter(|value| !value.is_empty());
        }
        if let Some(value) = arg.strip_prefix("--launch=")
            && !value.is_empty()
        {
            return Some(value.to_string());
        }
    }
    None
}

#[cfg(test)]
#[path = "../tests/core/cli.rs"]
mod tests;
