//! A stalled drop target must not hold the Wayland event queue or a worker forever.
use std::{
    fs::File,
    io::{self, Write},
    os::fd::{AsRawFd, OwnedFd},
    sync::Arc,
    time::{Duration, Instant},
};

pub(super) fn send(fd: OwnedFd, bytes: Arc<[u8]>) {
    // Without a writer thread the pipe closes and the target reads no data.
    let _ = crate::background::spawn_named("wayland-drag-source", move || {
        // The target may close its end early, which ends the transfer.
        let _ = write_payload(fd, &bytes, Duration::from_secs(4));
    });
}

fn write_payload(fd: OwnedFd, mut bytes: &[u8], timeout: Duration) -> io::Result<()> {
    let mut writer = File::from(fd);
    let fd = writer.as_raw_fd();
    // SAFETY: writer owns this descriptor throughout the fcntl call.
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    if flags < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: writer still owns the descriptor and flags came from F_GETFL.
    if unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0 {
        return Err(io::Error::last_os_error());
    }
    let start = Instant::now();
    let mut poll_fd = libc::pollfd {
        fd,
        events: libc::POLLOUT,
        revents: 0,
    };
    while !bytes.is_empty() {
        if start.elapsed() >= timeout {
            return Err(io::ErrorKind::TimedOut.into());
        }
        match writer.write(bytes) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(written) => bytes = &bytes[written..],
            Err(error) if error.kind() == io::ErrorKind::Interrupted => (),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                let millis = timeout.saturating_sub(start.elapsed()).as_millis();
                let wait = i32::try_from(millis).unwrap_or(i32::MAX).max(1);
                // SAFETY: poll_fd is an initialized single-element descriptor array.
                if unsafe { libc::poll(&raw mut poll_fd, 1, wait) } < 0 {
                    let error = io::Error::last_os_error();
                    if error.kind() != io::ErrorKind::Interrupted {
                        return Err(error);
                    }
                }
            }
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::write_payload;
    use std::{io::Read, os::unix::net::UnixStream, time::Duration};

    #[test]
    fn writes_the_entire_payload_and_closes_the_descriptor() -> std::io::Result<()> {
        let (mut reader, writer) = UnixStream::pair()?;
        let expected = vec![b'a'; 1024 * 1024];
        let received = std::thread::scope(|scope| {
            let transfer =
                scope.spawn(|| write_payload(writer.into(), &expected, Duration::from_secs(2)));
            let mut received = Vec::new();
            reader.read_to_end(&mut received)?;
            transfer.join().unwrap()?;
            Ok::<_, std::io::Error>(received)
        })?;
        assert_eq!(received, expected);
        Ok(())
    }

    #[test]
    fn unread_payload_times_out() -> std::io::Result<()> {
        let (_reader, writer) = UnixStream::pair()?;
        let payload = vec![0; 1024 * 1024];
        let error = write_payload(writer.into(), &payload, Duration::from_millis(50)).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
        Ok(())
    }
}
