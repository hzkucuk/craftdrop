// Windows: embeds the app icon and version details into craftdrop.exe, so
// Explorer, Start search, shortcuts and Apps & features show the CraftDrop icon.
fn main() {
    println!("cargo:rerun-if-changed=packaging/icon/craftdrop.ico");
    println!("cargo:rerun-if-env-changed=CRAFTDROP_SKIP_RC");
    // CRAFTDROP_SKIP_RC: type-check the Windows build from another OS.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || std::env::var_os("CRAFTDROP_SKIP_RC").is_some()
    {
        return;
    }
    let dir = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let ico = dir.join("packaging").join("icon").join("craftdrop.ico");
    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    let mut nums: Vec<u32> = version
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|p| p.parse().ok())
        .collect();
    nums.resize(4, 0);
    let numeric = format!("{},{},{},{}", nums[0], nums[1], nums[2], nums[3]);
    let rc = format!(
        r#"1 ICON "{ico}"

1 VERSIONINFO
FILEVERSION {numeric}
PRODUCTVERSION {numeric}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "041F04B0"
    BEGIN
      VALUE "CompanyName", "hzkucuk"
      VALUE "FileDescription", "CraftDrop"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "craftdrop"
      VALUE "OriginalFilename", "craftdrop.exe"
      VALUE "ProductName", "CraftDrop"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x41F, 1200
  END
END
"#,
        ico = ico.display().to_string().replace('\\', "\\\\"),
    );
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("craftdrop.rc");
    std::fs::write(&out, rc).unwrap();
    embed_resource::compile(&out, embed_resource::NONE)
        .manifest_optional()
        .unwrap();
}
