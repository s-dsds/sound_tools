//! `hum mcp`: what an assistant's program starts to reach the running Hum.

use crate::command::{Args, Command, Opt, Stop};
use crate::remote;
use hum_ops::Toolbox;

pub const COMMAND: Command = Command {
    name: "mcp",
    about: "lets an assistant work on the song that is open in Hum; started by the assistant's program",
    more: "\
It speaks the Model Context Protocol over standard input and output until its input ends, and passes the calls on to
the Hum that is running, if assistants are allowed there. docs/hum-assistants.md says how to set it up.",
    words: &[],
    options: &[Opt::value("--socket", "PATH", "where the running Hum waits, if not in the usual place")],
    examples: &["claude mcp add --scope user hum -- /full/path/hum mcp"],
    run,
};

fn run(args: &Args) -> Result<(), Stop> {
    let socket = args.path("--socket").map_or_else(hum_mcp::default_socket, Ok)?;
    // Nothing but the protocol may reach standard output from here on.
    hum_mcp::run(&remote::table(&Toolbox::new()), &socket)
        .map_err(|error| Stop::Failed(format!("the assistant's program could not be read: {error}.")))
}
