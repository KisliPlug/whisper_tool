//! Reaching the program behind a socket file.

use std::io;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use rustix::net::sockopt::{Timeout, set_socket_timeout};
use rustix::net::{
    AddressFamily, SocketAddrUnix, SocketFlags, SocketType, connect as connect_socket, socket_with,
};

use super::protocol::name_timeout;

/// For every single step: connecting, sending, and each piece of the reply.
const PATIENCE: Duration = Duration::from_secs(2);

/// Connects without waiting forever for a program that hangs.
pub(super) fn connect(path: &Path) -> io::Result<UnixStream> {
    let socket = socket_with(AddressFamily::UNIX, SocketType::STREAM, SocketFlags::CLOEXEC, None)?;
    // Connecting waits while the queue of the other side is full. The limit for sending ends that,
    // but only if it is set before. The standard library cannot do it.
    set_socket_timeout(&socket, Timeout::Send, Some(PATIENCE))?;
    set_socket_timeout(&socket, Timeout::Recv, Some(PATIENCE))?;
    connect_socket(&socket, &SocketAddrUnix::new(path)?).map_err(|error| name_timeout(error.into()))?;
    Ok(UnixStream::from(socket))
}
