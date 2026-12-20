use super::*;
use crate::{
    CancellationToken,
    download::Downloader,
    manifest::{Manifest, Platform},
    repository::Resolved,
};
use std::fs;

#[tokio::test]
#[ignore = "downloads a real Temurin JRE from Foojay"]
async fn disco_install_and_offline_reuse() -> Result<()> {
    let root = tempfile::tempdir()?;
    let repo = JavaRepository::new(root.path().into());
    let cancel = CancellationToken::new();
    let network = Downloader::new(2, 1, None)?;
    let installer = Installer {
        root: root.path(),
        network: &network,
        cancel: &cancel,
    };
    let candidates = installer
        .disco_candidates(Distribution::Temurin, &Platform::current())
        .await?;
    let candidate = candidates
        .iter()
        .find(|c| c.major() == 21 && c.kind() == PackageType::Jre)
        .ok_or(Error::Invalid("no JRE"))?;
    let java = repo.install_disco(&installer, candidate, false).await?;
    let offline = Downloader::local_only();
    let installed = repo
        .install_disco(
            &Installer {
                network: &offline,
                ..installer
            },
            candidate,
            false,
        )
        .await?;
    assert_eq!(
        installed.binary.canonicalize()?,
        java.binary.canonicalize()?
    );
    repo.uninstall(&installed)?;
    assert!(!installed.binary.exists());
    Ok(())
}

#[tokio::test]
#[ignore = "queries live Foojay catalogs"]
async fn distribution_catalogs() -> Result<()> {
    let network = Downloader::new(2, 1, None)?;
    let cancel = CancellationToken::new();
    let installer = Installer {
        root: Path::new("."),
        network: &network,
        cancel: &cancel,
    };
    use Distribution::*;
    for distribution in [Temurin, Corretto, Liberica, Semeru, GraalVm, Zulu] {
        let p = Platform {
            os: "windows",
            arch: "amd64",
            bits: 64,
            ..Platform::host("")
        };
        let result = installer.disco_candidates(distribution, &p).await;
        eprintln!("{distribution:?}: {:?}", result.as_ref().map(Vec::len));
        assert!(!result?.is_empty());
    }
    Ok(())
}

#[tokio::test]
#[ignore = "downloads Mojang Java from piston-meta"]
async fn mojang_install_and_offline_reuse() -> Result<()> {
    let root = tempfile::tempdir()?;
    let repo = JavaRepository::new(root.path().into());
    let cancel = CancellationToken::new();
    let network = Downloader::new(8, 1, None)?;
    let installer = Installer {
        root: root.path(),
        network: &network,
        cancel: &cancel,
    };
    let version = JavaVersion {
        component: Some("java-runtime-delta".into()),
        major_version: 21,
    };
    let java = repo.install_mojang(&installer, &version, true).await?;
    let offline = Downloader::local_only();
    let installed = repo
        .install_mojang(
            &Installer {
                network: &offline,
                ..installer
            },
            &version,
            false,
        )
        .await?;
    assert_eq!(
        installed.binary.canonicalize()?,
        java.binary.canonicalize()?
    );
    repo.uninstall(&installed)
}

fn constraints(game: &str, json: &str, os: &str) -> JavaConstraints {
    let manifest = Manifest::parse(json.as_bytes()).unwrap();
    let resolved = Resolved {
        id: "test",
        base: game,
        jar: game,
        layers: vec![&manifest],
    };
    resolved.java_constraints(&Platform {
        os,
        arch: "amd64",
        bits: 64,
        ..Platform::host("")
    })
}

fn runtime(version: &str) -> Java {
    Java {
        binary: version.into(),
        major: major(version).unwrap(),
        version: version.into(),
        os: "Windows".into(),
        architecture: "x86_64".into(),
        vendor: "test".into(),
        package: PackageType::Jre,
    }
}

#[test]
fn vanilla_floors_and_manifest_precedence() {
    for (game, min) in [
        ("1.12.2", None),
        ("1.13", Some(8)),
        ("1.16.5", Some(8)),
        ("1.17.1", Some(16)),
        ("1.18", Some(17)),
        ("1.20.4", Some(17)),
        ("1.20.5", Some(21)),
        ("26.1", Some(25)),
        ("custom", None),
    ] {
        assert_eq!(constraints(game, "{}", "windows").minimum, min, "{game}");
    }
    let c = constraints(
        "1.7.10",
        r#"{"javaVersion":{"majorVersion":25,"component":"custom"}}"#,
        "linux",
    );
    assert_eq!(
        (c.minimum, c.maximum, c.component.as_deref()),
        (Some(25), None, Some("custom"))
    );
    assert_eq!(constraints("1.7.10", "{}", "linux").maximum, Some(8));
}

#[test]
fn launchwrapper_and_legacy_forge() {
    let c = constraints(
        "1.7.2",
        r#"{"javaVersion":{"majorVersion":8},"mainClass":"net.minecraft.launchwrapper.Launch","libraries":[{"name":"net.minecraft:launchwrapper:1.12"},{"name":"net.minecraftforge:forge:1.7.2-10.12.0"}]}"#,
        "windows",
    );
    assert_eq!((c.minimum, c.maximum, c.preferred), (None, Some(8), 7));
    assert!(c.accepts(&runtime("1.7.0_80")));
    assert!(!c.accepts(&runtime("11")));
    let modern = constraints(
        "1.12.2",
        r#"{"mainClass":"net.minecraft.launchwrapper.Launch","libraries":[{"name":"net.minecraft:launchwrapper:1.13"}]}"#,
        "windows",
    );
    assert_eq!(modern.maximum, None);
}

#[test]
fn cleanroom_alpha_changes_floor_and_skips_linux_cap() {
    for (v, expected) in [("0.4.9", 21), ("0.5.0-alpha", 25)] {
        let json = format!(r#"{{"libraries":[{{"name":"com.cleanroommc:cleanroom:{v}"}}]}}"#);
        let c = constraints("1.12.2", &json, "linux");
        assert_eq!((c.minimum, c.maximum), (Some(expected), None));
    }
}

#[test]
fn modlauncher_and_old_java_warnings_are_soft() {
    let c = constraints("1.16.5", r#"{"id":"forge","version":"36.2.23"}"#, "windows");
    for (ok, bad) in [
        ("1.8.0_320", "1.8.0_321"),
        ("11.0.13", "11.0.14"),
        ("15.0.5", "15.0.6"),
        ("17.0.1", "17.0.2"),
    ] {
        assert!(!c.warnings(&runtime(ok)).contains(&JavaWarning::ModLauncher));
        assert!(
            c.warnings(&runtime(bad))
                .contains(&JavaWarning::ModLauncher)
        );
        assert!(c.accepts(&runtime(bad)));
    }
    assert_eq!(
        c.warnings(&runtime("1.8.0_50")),
        vec![JavaWarning::OldJava8]
    );
    assert!(c.warnings(&runtime("1.8.0_51")).is_empty());
    let fixed = constraints("1.16.5", r#"{"id":"forge","version":"36.2.24"}"#, "windows");
    assert!(fixed.warnings(&runtime("1.8.0_402")).is_empty());
}

#[test]
fn selection_ranks_patch_and_rejects_wrong_platform() {
    let c = constraints("1.18", "{}", "windows");
    let mut arm = runtime("17.0.30");
    arm.architecture = "aarch64".into();
    let mut linux = runtime("17.0.40");
    linux.os = "Linux".into();
    let list = [
        arm,
        linux,
        runtime("16"),
        runtime("21"),
        runtime("17.0.9"),
        runtime("17.0.10"),
    ];
    assert!(c.select(&list[..3]).is_none());
    assert_eq!(c.select(&list[..4]).unwrap().major, 21);
    assert_eq!(c.select(&list).unwrap().version, "17.0.10");
}

pub(super) fn fake_home(home: &Path) -> Result<()> {
    fs::create_dir_all(home.join("bin"))?;
    fs::write(
        home.join("release"),
        format!(
            "JAVA_VERSION=\"21.0.3\"\nOS_ARCH=\"{}\"\nIMPLEMENTOR=\"test\"\n",
            std::env::consts::ARCH
        ),
    )?;
    fs::write(
        home.join(if cfg!(windows) {
            "bin/java.exe"
        } else {
            "bin/java"
        }),
        b"java",
    )?;
    Ok(())
}

#[test]
fn registered_homes_persist_and_are_never_deleted() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path().join("external");
    let root = tmp.path().join("managed");
    let repo = JavaRepository::new(root.clone());
    assert!(repo.register(&home).is_err());
    fake_home(&home)?;
    let java = repo.register(&home)?;
    repo.register(&home.join("."))?;
    let reopened = JavaRepository::new(root);
    assert_eq!(reopened.registered()?.len(), 1);
    assert!(reopened.discover()?.iter().any(|j| j.binary == java.binary));
    assert!(reopened.uninstall(&java).is_err());
    assert!(reopened.unregister(&home)?);
    assert!(java.binary.exists());
    Ok(())
}

#[test]
fn inherited_game_patch_and_last_java_declaration_win() {
    let game =
        Manifest::parse(br#"{"id":"game","version":"1.20.5","javaVersion":{"majorVersion":21}}"#)
            .unwrap();
    let patch =
        Manifest::parse(br#"{"id":"forge","version":"50.0.0","javaVersion":{"majorVersion":25}}"#)
            .unwrap();
    let game = Resolved {
        id: "custom",
        jar: "custom",
        base: "custom",
        layers: vec![&game, &patch],
    };
    let c = game.java_constraints(&Platform::host(""));
    assert_eq!((c.minimum, c.preferred), (Some(25), 25));
    assert_eq!(
        c.mojang_version().unwrap().component.as_deref(),
        Some("java-runtime-epsilon")
    );
}
#[test]
fn version_syntax_and_bad_inputs() {
    for (version, v) in [
        ("8u321", Some(8)),
        ("1.8.0_51", Some(8)),
        ("21-ea+7", Some(21)),
        ("1.", None),
        ("0", None),
        ("jdk17", None),
        ("4294967296", None),
    ] {
        assert_eq!(major(version), v);
    }
}
