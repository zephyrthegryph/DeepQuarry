//! DM parameter annotations shared by image producers.
pub fn input_restriction(name: &str) -> Option<u32> {
    Some(match name {
        "anything" => 0x1000,
        "mob" => 1,
        "obj" => 2,
        "text" => 4,
        "num" => 8,
        "file" => 0x10,
        "turf" => 0x20,
        "null" => 0x80,
        "area" => 0x100,
        "icon" => 0x200,
        "sound" => 0x400,
        "message" => 0x800,
        _ => return None,
    })
}
pub fn parameter_flags(path: Option<&str>) -> Option<u32> {
    let path = path.unwrap_or("").trim_start_matches('/');
    Some(match path.split('/').next().unwrap_or("") {
        "" | "datum" | "client" | "list" | "image" | "matrix" | "regex" | "savefile"
        | "mutable_appearance" | "appearance" | "generator" | "alist" | "database"
        | "exception" | "icon" | "sound" | "callee" => 0,
        "atom" if path == "atom/movable" || path.starts_with("atom/movable/") => 3,
        "atom" => 0x123,
        "mob" => 1,
        "obj" => 2,
        "turf" => 0x20,
        "area" => 0x100,
        _ => return None,
    })
}
