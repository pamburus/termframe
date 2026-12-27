use super::npm_command;

#[test]
fn windows_uses_the_installed_npm_launcher_when_node_is_present() {
    let installed = npm_command(true, |file| matches!(file, "node.exe" | "npm.cmd"));
    assert_eq!(installed.get_program(), "npm.cmd");
    for only in ["node.exe", "npm.cmd"] {
        assert_eq!(npm_command(true, |file| file == only).get_program(), "uv");
    }
}
