//! Classify common launch failures without retaining raw game logs.
use crate::Result;

#[derive(Debug, PartialEq, Eq)]
pub enum Cause {
    JavaTooOld { minimum: Option<u32> },
    OutOfMemory,
    GraphicsDriver,
    MissingLibrary,
    ModConflict,
    MissingMod,
    ModResolution,
    InvalidJar,
    NativeLibrary,
    GameAlreadyRunning,
}
pub struct Report<'a> {
    pub causes: Vec<Cause>,
    pub report_path: Option<&'a str>,
}
pub fn analyze(text: &str) -> Result<Report<'_>> {
    let mut causes = Vec::new();
    if text.contains("UnsupportedClassVersionError") {
        let class = regex::Regex::new(r"UnsupportedClassVersionError: [^\r\n]*?version (\d+)\.0")?;
        let minimum = class
            .captures(text)
            .and_then(|c| c[1].parse::<u32>().ok())
            .and_then(|v| v.checked_sub(44));
        causes.push(Cause::JavaTooOld { minimum })
    }
    for (cause, signals) in [
        (
            Cause::OutOfMemory,
            &[
                "OutOfMemoryError",
                "Out of Memory Error",
                "Too small maximum heap",
                "physical RAM or swap space",
                "Could not reserve enough space",
            ][..],
        ),
        (
            Cause::GraphicsDriver,
            &[
                "does not appear to support OpenGL",
                "Pixel format not accelerated",
                "GLXBadFBConfig",
                "Couldn't set pixel format",
            ],
        ),
        (
            Cause::NativeLibrary,
            &["UnsatisfiedLinkError", "Failed to locate library"],
        ),
        (
            Cause::MissingLibrary,
            &["ClassNotFoundException", "NoClassDefFoundError"],
        ),
        (
            Cause::ModConflict,
            &["Found conflicting mods", "Incompatible mods found"],
        ),
        (
            Cause::MissingMod,
            &[
                "Could not find required mod",
                "Missing mandatory dependencies",
            ],
        ),
        (
            Cause::ModResolution,
            &["ModResolutionException", "ModLoadingException"],
        ),
        (
            Cause::InvalidJar,
            &[
                "SHA1 digest error for",
                "signer information does not match",
                "zip END header not found",
            ],
        ),
        (
            Cause::GameAlreadyRunning,
            &[
                "already locked by another process",
                "session.lock: already locked",
            ],
        ),
    ] {
        if signals.iter().any(|s| text.contains(s)) {
            causes.push(cause)
        }
    }
    let report_path = text.lines().rev().find_map(|line| {
        line.split_once("Crash report saved to: #@!@# ")
            .map(|(_, path)| path.trim())
    });
    Ok(Report {
        causes,
        report_path,
    })
}
