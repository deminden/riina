//! The steps every X11 selection exchange shares: a hidden window to receive
//! events, complete properties and the reply that ends a request.
use x11rb::{
    connection::Connection,
    protocol::xproto::{
        Atom, ConnectionExt as _, CreateWindowAux, EventMask, PropMode, SELECTION_NOTIFY_EVENT,
        SelectionNotifyEvent, SelectionRequestEvent, Window, WindowClass,
    },
    wrapper::ConnectionExt as _,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// Create an input-only window that never appears and reports `events`.
pub(super) fn hidden_window(
    conn: &impl Connection,
    root: Window,
    events: EventMask,
) -> Result<Window> {
    let window = conn.generate_id()?;
    conn.create_window(
        0,
        window,
        root,
        0,
        0,
        1,
        1,
        0,
        WindowClass::INPUT_ONLY,
        0,
        &CreateWindowAux::new().event_mask(events),
    )?
    .check()?;
    Ok(window)
}

/// Tell the requestor which property holds its data, or `NONE` for a refusal.
pub(super) fn answer(
    conn: &impl Connection,
    request: &SelectionRequestEvent,
    property: Atom,
) -> Result<()> {
    conn.send_event(
        false,
        request.requestor,
        EventMask::NO_EVENT,
        SelectionNotifyEvent {
            response_type: SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: request.time,
            requestor: request.requestor,
            selection: request.selection,
            target: request.target,
            property,
        },
    )?
    .check()?;
    Ok(())
}

/// Write bytes in requests the server accepts.
pub(super) fn write_bytes(
    conn: &impl Connection,
    requestor: Window,
    property: Atom,
    kind: Atom,
    bytes: &[u8],
) -> Result<()> {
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
