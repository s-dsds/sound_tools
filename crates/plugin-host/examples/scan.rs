//! Scans one plugin file and prints what is in it: the child that `ChildScan` starts.

fn main() {
    if let Some(path) = std::env::args_os().next_back() {
        plugin_host::print_scan(path.as_ref());
    }
}
