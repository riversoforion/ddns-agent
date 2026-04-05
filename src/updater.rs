use crate::config::Config;

/// Run the IP update loop. Loads config, then polls until signalled to stop.
pub fn run() {
    let _config = Config::load();
    todo!()
}
