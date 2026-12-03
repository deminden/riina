use super::{
    Endpoint, Operation, PlayerInterface, Request, RootInterface, Snapshot, Transport, WindowAction,
};
use crate::platform::system_media_session::linux::projection::Media;
use riina_core::sync::lock;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;

#[test]
fn loading_keeps_application_and_window_controls_available() {
    let snapshot = Arc::new(Mutex::new(Snapshot {
        loading: Some(17),
        ..Snapshot::default()
    }));
    let (sender, mut requests) = mpsc::channel(4);
    let endpoint = Endpoint::new(snapshot.clone(), sender);
    let root = RootInterface(endpoint.clone());
    let player = PlayerInterface(endpoint);

    root.quit().unwrap();
    root.raise().unwrap();
    root.set_fullscreen(true).unwrap();
    player.stop().unwrap();

    assert!(matches!(requests.try_recv(), Ok(Request::Quit)));
    assert!(matches!(
        requests.try_recv(),
        Ok(Request::Window {
            route: 17,
            action: WindowAction::Raise,
        })
    ));
    assert!(matches!(
        requests.try_recv(),
        Ok(Request::Window {
            route: 17,
            action: WindowAction::Fullscreen(true),
        })
    ));
    assert_eq!(
        requests.try_recv().unwrap_err(),
        mpsc::error::TryRecvError::Empty
    );

    *lock(&snapshot) = Snapshot {
        media: Some(Media {
            route: 17,
            generation: 8,
            ..Media::default()
        }),
        ..Snapshot::default()
    };
    player.stop().unwrap();
    assert!(matches!(
        requests.try_recv(),
        Ok(Request::Playback {
            route: 17,
            generation: 8,
            operation: Operation::Transport(Transport::Stop),
        })
    ));
}
