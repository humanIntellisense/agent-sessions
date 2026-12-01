pub fn shell_args(shell: &str) -> Vec<String> {
    vec![shell.to_string(), "-l".to_string()]
}
