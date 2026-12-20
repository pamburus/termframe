pub(crate) mod rust;
pub(crate) mod toml;

use anyhow::Result;

pub(crate) fn report(check: bool) -> Result<()> {
    if check {
        println!("✓ Formatting is correct");
    } else {
        println!("✓ All files formatted successfully");
    }
    Ok(())
}
