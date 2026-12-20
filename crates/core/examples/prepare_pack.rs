//! Build-time only. Read a supplied season collection, never a game installation.
//! Copy only catalog matches into a new, empty staging directory.
use apex_legacy_core::{catalog, integrity, paths, storage, Error, Result};
use std::{env, fs, path::PathBuf};

fn main() -> Result<()> {
    let mut args = env::args_os().skip(1).map(PathBuf::from);
    let source = paths::clean(&args.next().ok_or(Error::Invalid("source"))?)?;
    let output = args.next().ok_or(Error::Invalid("output"))?;
    if args.next().is_some() || !output.is_absolute() || output.starts_with(&source) {
        return Err(Error::Invalid("output"));
    }
    let mut matches = Vec::new();
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some((number, _)) = name.to_str().and_then(|s| s.split_once('_')) else {
            continue;
        };
        let Ok(season) = number.parse::<u16>() else {
            continue;
        };
        let folder = paths::clean(&entry.path())?;
        if !folder.is_dir() {
            continue;
        }
        let file = folder.join("media").join("respawn.bik");
        if !file.try_exists()? {
            eprintln!("S{season:02} missing media/respawn.bik");
            continue;
        }
        let info = integrity::bink(&file)?;
        let name = catalog::pack_name(season, &info)?;
        println!("S{season:02} {name} verified");
        matches.push((file, name, info.sha256));
    }
    if matches.is_empty() {
        return Err(Error::Invalid("empty_collection"));
    }
    fs::create_dir(&output)?;
    for (file, name, hash) in matches {
        let target = output.join(name);
        storage::copy_new(&file, &target)?;
        integrity::verify(&target, &hash)?;
    }
    Ok(())
}
