//! Platform resources a Windows or Linux player keeps until decoder shutdown.
use crate::platform::{
    PictureInPictureSession, PlayerScrollMonitor, PluginMenuObservation, PluginPresenters,
    SystemMediaSession,
};

pub(crate) struct SessionExtras {
    _plugin_presenters: PluginPresenters,
    system_media: SystemMediaSession,
    picture_in_picture: PictureInPictureSession,
}

impl SessionExtras {
    pub(crate) fn new(
        presenters: PluginPresenters,
        system_media: SystemMediaSession,
        picture_in_picture: PictureInPictureSession,
        _menu_observation: PluginMenuObservation,
        _scroll_monitor: PlayerScrollMonitor,
    ) -> Self {
        Self {
            _plugin_presenters: presenters,
            system_media,
            picture_in_picture,
        }
    }

    pub(crate) fn prepare_to_close(&self) {
        self.picture_in_picture.prepare_to_close();
        self.system_media.prepare_to_close();
    }
}
