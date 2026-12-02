//! Publish X11 selection bytes only after the requestor's property is complete.
use x11rb::{
    connection::Connection,
    protocol::xproto::{Atom, PropMode, Window},
    wrapper::ConnectionExt as _,
};

pub(super) fn write_bytes(
    conn: &impl Connection,
    requestor: Window,
    property: Atom,
    kind: Atom,
    bytes: &[u8],
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let bytes_per_request = conn.maximum_request_bytes().saturating_sub(32).max(1);
    let mut chunks = bytes.chunks(bytes_per_request);
    conn.change_property8(
        PropMode::REPLACE,
        requestor,
        property,
        kind,
        chunks.next().unwrap_or_default(),
    )?
    .check()?;
    for chunk in chunks {
        conn.change_property8(PropMode::APPEND, requestor, property, kind, chunk)?
            .check()?;
    }
    Ok(())
}
