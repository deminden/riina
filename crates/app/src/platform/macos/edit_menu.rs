//! AppKit keeps native editing on the first responder. Slint text inputs use
//! their own clipboard and undo stack through the same menu.
use super::menu_labels::MenuLabels;
use super::view::content_view;
use crate::platform::text_edit::{Edit, Editor};
use crate::{PlayerWindow, PreferencesWindow};
use objc2::{
    MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, Bool, NSObject, Sel},
    sel,
};
use objc2_app_kit::{NSApplication, NSMenu, NSMenuItem, NSMenuItemValidation};
use objc2_foundation::{NSObjectProtocol, NSString};
use slint::{ComponentHandle, Weak, winit_030::WinitWindowAccessor};
use std::{
    any::Any,
    cell::{OnceCell, RefCell},
    collections::HashMap,
};

mod commands;
mod speech;

use commands::{Action, COMMANDS, Command, SPEECH_COMMANDS, TRANSFORMATION_COMMANDS, command_at};

const EDIT_MENU_TAG: isize = 114082;

thread_local! {
    static TARGET: OnceCell<Retained<EditTarget>> = const { OnceCell::new() };
    static EDITORS: RefCell<HashMap<usize, TrackedEditor>> = RefCell::default();
}

#[derive(Clone)]
struct TrackedEditor {
    text: Editor,
    owner: EditorOwner,
}

#[derive(Clone)]
enum EditorOwner {
    Player(Weak<PlayerWindow>),
    Settings(Weak<PreferencesWindow>),
    Other,
}

define_class!(
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    struct EditTarget;

    // SAFETY: NSObject supplies the protocol implementation.
    unsafe impl NSObjectProtocol for EditTarget {}

    // SAFETY: AppKit invokes this validation on the main thread for our edit items.
    unsafe impl NSMenuItemValidation for EditTarget {
        #[unsafe(method(validateMenuItem:))]
        fn validate_menu_item(&self, item: &NSMenuItem) -> bool {
            with_edit(self.mtm(), item, false)
        }
    }

    impl EditTarget {
        #[unsafe(method(riinaEdit:))]
        fn perform_edit(&self, sender: Option<&NSMenuItem>) {
            if let Some(sender) = sender {
                with_edit(self.mtm(), sender, true);
            }
        }
    }
);

pub(in crate::platform) fn track<T: ComponentHandle + 'static>(component: &T) {
    let window = component.window();
    let component_type = component as &dyn Any;
    let owner = if let Some(player) = component_type.downcast_ref::<PlayerWindow>() {
        EditorOwner::Player(player.as_weak())
    } else if let Some(settings) = component_type.downcast_ref::<PreferencesWindow>() {
        EditorOwner::Settings(settings.as_weak())
    } else {
        EditorOwner::Other
    };
    if window
        .with_winit_window(|native| register(native, window, owner.clone()))
        .is_some()
    {
        return;
    }
    let weak = component.as_weak();
    // Fails only after the event loop has closed, when no window is left to update.
    let _ = slint::spawn_local(async move {
        if let Some(component) = weak.upgrade()
            && let Ok(native) = component.window().winit_window().await
        {
            register(&native, component.window(), owner);
        }
    });
}

fn register(
    native: &slint::winit_030::winit::window::Window,
    window: &slint::Window,
    owner: EditorOwner,
) {
    if let Some(view) = content_view(native) {
        EDITORS.with_borrow_mut(|editors| {
            editors.retain(|_, editor| editor.text.is_live());
            editors.insert(
                std::ptr::from_ref(view) as usize,
                TrackedEditor {
                    text: Editor::new(window),
                    owner,
                },
            );
        });
    }
}

pub(in crate::platform) fn install(
    main: MainThreadMarker,
    parent: &NSMenuItem,
    labels: &MenuLabels,
) {
    if parent.tag() != EDIT_MENU_TAG {
        parent.setSubmenu(Some(&new(main, labels)));
        parent.setTag(EDIT_MENU_TAG);
    }
}

pub(in crate::platform) fn parent(
    main: MainThreadMarker,
    labels: &MenuLabels,
) -> Retained<NSMenuItem> {
    let parent = row(main, &labels.edit_title, None, "", None);
    install(main, &parent, labels);
    parent
}

fn new(main: MainThreadMarker, labels: &MenuLabels) -> Retained<NSMenu> {
    let menu = submenu(main, &labels.edit_title);
    let target = TARGET.with(|target| {
        target
            .get_or_init(|| {
                let allocated = EditTarget::alloc(main);
                // SAFETY: the allocated main-thread object has no uninitialized ivars.
                unsafe { msg_send![allocated, init] }
            })
            .clone()
    });
    add_commands(main, &menu, labels, &target, COMMANDS, 0);
    menu.addItem(&NSMenuItem::separatorItem(main));
    let transformations = submenu(main, &labels.transformations);
    add_commands(
        main,
        &transformations,
        labels,
        &target,
        TRANSFORMATION_COMMANDS,
        COMMANDS.len(),
    );
    let transform_item = row(main, &labels.transformations, None, "", None);
    transform_item.setSubmenu(Some(&transformations));
    menu.addItem(&transform_item);
    let speech = submenu(main, &labels.speech);
    add_commands(
        main,
        &speech,
        labels,
        &target,
        SPEECH_COMMANDS,
        COMMANDS.len() + TRANSFORMATION_COMMANDS.len(),
    );
    let speech_item = row(main, &labels.speech, None, "", None);
    speech_item.setSubmenu(Some(&speech));
    menu.addItem(&speech_item);
    menu
}

fn add_commands(
    main: MainThreadMarker,
    menu: &NSMenu,
    labels: &MenuLabels,
    target: &EditTarget,
    commands: &[Command],
    offset: usize,
) {
    for (index, command) in commands.iter().enumerate() {
        if matches!(command.action, Action::Edit(Edit::Cut)) {
            menu.addItem(&NSMenuItem::separatorItem(main));
        }
        let item = row(
            main,
            (command.title)(labels),
            Some(sel!(riinaEdit:)),
            command.shortcut,
            Some(target),
        );
        item.setKeyEquivalentModifierMask(command.modifiers);
        item.setTag((offset + index) as isize);
        menu.addItem(&item);
    }
}

fn submenu(main: MainThreadMarker, title: &str) -> Retained<NSMenu> {
    NSMenu::initWithTitle(NSMenu::alloc(main), &NSString::from_str(title))
}

fn row(
    main: MainThreadMarker,
    title: &str,
    action: Option<Sel>,
    key: &str,
    target: Option<&AnyObject>,
) -> Retained<NSMenuItem> {
    // SAFETY: these selectors have the AppKit sender signature. The custom
    // target is retained on the main thread for the life of the menu bar.
    unsafe {
        let row = NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(main),
            &NSString::from_str(title),
            action,
            &NSString::from_str(key),
        );
        row.setTarget(target);
        row
    }
}

fn with_edit(main: MainThreadMarker, row: &NSMenuItem, apply: bool) -> bool {
    let Ok(tag) = usize::try_from(row.tag()) else {
        return false;
    };
    let Some(command) = command_at(tag) else {
        return false;
    };
    if matches!(command.action, Action::StopSpeech) && speech::stop(main, apply) {
        return true;
    }
    let app = NSApplication::sharedApplication(main);
    let Some(responder) = app.keyWindow().and_then(|window| window.firstResponder()) else {
        return false;
    };
    let editor = EDITORS.with_borrow(|editors| {
        editors
            .get(&(Retained::as_ptr(&responder) as usize))
            .filter(|editor| editor.text.is_live())
            .cloned()
    });
    if let Some(editor) = editor {
        let edit = match command.action {
            Action::Edit(edit) => edit,
            Action::Transform(case) => {
                return editor
                    .text
                    .transform_text(apply, |text| case.transform(text));
            }
            Action::StartSpeech => return speech::start(main, &editor.text, apply),
            Action::StopSpeech => return forward(main, &app, command, row, apply),
        };
        return match editor.owner {
            EditorOwner::Player(player) => player.upgrade().map_or_else(
                || editor.text.perform(edit, apply),
                |player| editor.text.player_edit(&player, edit, apply),
            ),
            EditorOwner::Settings(settings)
                if apply
                    && edit == Edit::Paste
                    && editor.text.has_text_focus()
                    && settings
                        .upgrade()
                        .is_some_and(|window| window.invoke_paste_advanced_option()) =>
            {
                true
            }
            EditorOwner::Settings(_) | EditorOwner::Other => editor.text.perform(edit, apply),
        };
    }
    forward(main, &app, command, row, apply)
}

fn forward(
    main: MainThreadMarker,
    app: &NSApplication,
    command: &Command,
    sender: &NSMenuItem,
    apply: bool,
) -> bool {
    let selector = (command.selector)();
    let proxy = row(
        main,
        &sender.title().to_string(),
        Some(selector),
        command.shortcut,
        None,
    );
    proxy.setTag(sender.tag());
    proxy.setKeyEquivalentModifierMask(command.modifiers);
    // SAFETY: use the standard one-argument editing selectors. The proxy
    // exposes the original action to validation without mutating the menu.
    unsafe {
        let Some(target) = app.targetForAction_to_from(selector, None, Some(&proxy)) else {
            return false;
        };
        if apply {
            return app.sendAction_to_from(selector, Some(&target), Some(&proxy));
        }
        let validates_menu: Bool = msg_send![&target, respondsToSelector: sel!(validateMenuItem:)];
        if validates_menu.as_bool() {
            let valid: Bool = msg_send![&target, validateMenuItem: &*proxy];
            return valid.as_bool();
        }
        let validates_ui: Bool =
            msg_send![&target, respondsToSelector: sel!(validateUserInterfaceItem:)];
        if validates_ui.as_bool() {
            let valid: Bool = msg_send![&target, validateUserInterfaceItem: &*proxy];
            return valid.as_bool();
        }
        true
    }
}
