//! Render exported blueprints with the fixture catalog from MapStudio.
use std::{env, fs, path::PathBuf};
use vg_layout::station_layout::{StationBlueprint, render_blueprint_sprites};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut args = env::args_os().skip(1);
    let dir = PathBuf::from(args.next().ok_or("expected a review directory")?);
    let catalog = fs::read(dir.join("sprites.json"))?;
    for name in args {
        let file = dir.join(name);
        let mut plan: StationBlueprint =
            serde_json::from_slice(&fs::read(file.with_extension("json"))?)?;
        let original =
            std::mem::replace(&mut plan.sprite_previews, serde_json::from_slice(&catalog)?);
        plan.sprite_previews.extend(original);
        let image = render_blueprint_sprites(&plan, &root)?;
        let dest = file.with_extension("textures.png");
        fs::write(&dest, image)?;
        println!("{}", dest.display());
    }
    Ok(())
}
