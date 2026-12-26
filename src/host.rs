//! Rune draws into the Tao window. WebView2 occupies only the model viewport.
use crate::ui::{view, State};
use rune::{
    embed::LayerHost,
    raw_window_handle::{HasDisplayHandle, HasWindowHandle},
    AppSpec, Cursor, Key, KeyEvent, Mods,
};
use std::{
    error::Error,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use tao::{
    event::{ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent},
    keyboard::Key as TaoKey,
    window::{CursorIcon, Window},
};
use wry::{
    dpi::{LogicalPosition, LogicalSize},
    Rect,
};

const HEADER: f64 = 64.0;
const SIDEBAR: f64 = 328.0;

pub struct Host {
    ui: LayerHost<State>,
    cursor: (f32, f32),
    icon: CursorIcon,
    mods: Mods,
    clock: Instant,
    minimized: bool,
    redraw: Arc<AtomicBool>,
    wake_at: Option<Instant>,
}

impl Host {
    pub fn new(window: &Window, state: State) -> Result<Self, Box<dyn Error>> {
        let scale = window.scale_factor();
        let size = window.inner_size().to_logical::<f32>(scale);
        let logical = (size.width.max(1.0), size.height.max(1.0));
        let spec = AppSpec::new("NyaTuber Studio", logical, State::default, view);
        let display = window.display_handle().map_err(|e| e.to_string())?;
        let handle = window.window_handle().map_err(|e| e.to_string())?;
        let redraw = Arc::new(AtomicBool::new(true));
        let wake = redraw.clone();
        // SAFETY: desktop owns the Tao window until after Host drops. The event
        // loop creates, drives and drops the layer on this same UI thread.
        // Its timer polls the wake flag. Worker threads never access the HWND.
        let ui = unsafe {
            LayerHost::from_window_handle(
                display.as_raw(),
                handle.as_raw(),
                &spec,
                state,
                logical,
                scale as f32,
                false,
                Arc::new(move || wake.store(true, Ordering::Release)),
            )?
        };
        Ok(Self {
            ui,
            cursor: (-1.0, -1.0),
            icon: CursorIcon::Default,
            mods: Mods::default(),
            clock: Instant::now(),
            minimized: size.width == 0.0 || size.height == 0.0,
            redraw,
            wake_at: None,
        })
    }

    pub fn request_redraw(&self) {
        self.redraw.store(true, Ordering::Release);
    }

    pub fn state_mut(&mut self) -> &mut State {
        self.request_redraw();
        let rt = self.ui.runtime_mut();
        rt.invalidate();
        &mut rt.state
    }

    /// Drive Rune's animation clock and deliver a queued action exactly once.
    pub fn frame(&mut self) -> Option<String> {
        // The WebGL child has its own render loop. The parent only needs a
        // swapchain image on input, repaint, a Rune wake or an active animation.
        if !self.minimized
            && (self.redraw.swap(false, Ordering::AcqRel)
                || self.wake_at.is_some_and(|t| t <= Instant::now()))
        {
            let frame = self.ui.frame();
            if frame.animating {
                self.request_redraw();
            }
            self.wake_at = frame
                .wake_after_secs
                .and_then(|secs| Duration::try_from_secs_f64(secs).ok())
                .and_then(|delay| Instant::now().checked_add(delay));
        }
        self.ui.runtime_mut().state.command.take()
    }

    pub fn bounds(&self, window: &Window) -> Rect {
        let size = window.inner_size().to_logical::<f64>(window.scale_factor());
        let (top, right) = if self.ui.runtime().state.clean {
            (0.0, 0.0)
        } else {
            (HEADER, SIDEBAR)
        };
        Rect {
            position: LogicalPosition::new(0.0, top).into(),
            size: LogicalSize::new((size.width - right).max(1.0), (size.height - top).max(1.0))
                .into(),
        }
    }

    fn resize(&mut self, width: u32, height: u32, scale: f64) {
        self.minimized = width == 0 || height == 0;
        if !self.minimized {
            let scale = scale as f32;
            self.ui
                .resize((width as f32 / scale, height as f32 / scale), scale);
        }
    }

    fn sync_cursor(&mut self, window: &Window) {
        let next = match self.ui.runtime().cursor() {
            Cursor::Pointer => CursorIcon::Hand,
            Cursor::Text => CursorIcon::Text,
            Cursor::Grab => CursorIcon::Grab,
            Cursor::Grabbing => CursorIcon::Grabbing,
            Cursor::ResizeEw | Cursor::ResizeColumn => CursorIcon::EwResize,
            Cursor::ResizeNs | Cursor::ResizeRow => CursorIcon::NsResize,
            Cursor::NotAllowed => CursorIcon::NotAllowed,
            _ => CursorIcon::Default,
        };
        // Tao calls Win32 SetCursor immediately. Only do this while over Rune,
        // leaving WebView2 in control of the cursor over its own child window.
        if self.icon != next {
            self.icon = next;
            window.set_cursor_icon(next);
        }
    }

    pub fn event(&mut self, window: &Window, event: &WindowEvent<'_>) {
        let scale = window.scale_factor() as f32;
        match event {
            WindowEvent::Resized(size) => self.resize(size.width, size.height, scale as f64),
            WindowEvent::ScaleFactorChanged {
                scale_factor,
                new_inner_size,
                ..
            } => {
                self.resize(new_inner_size.width, new_inner_size.height, *scale_factor);
            }
            WindowEvent::CursorMoved { position, .. } => {
                let (x, y) = (position.x as f32 / scale, position.y as f32 / scale);
                self.cursor = (x, y);
                self.ui.runtime_mut().pointer_move(x, y);
                self.sync_cursor(window);
            }
            WindowEvent::CursorLeft { .. } => {
                self.ui.runtime_mut().pointer_leave();
            }
            WindowEvent::Focused(focused) => {
                let rt = self.ui.runtime_mut();
                if !*focused {
                    self.mods = Mods::default();
                    rt.cancel_pointer();
                }
                rt.window_focus(*focused);
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => {
                let (x, y) = self.cursor;
                let rt = self.ui.runtime_mut();
                match state {
                    ElementState::Pressed => {
                        // The WebView child can still own keyboard focus when
                        // Tao gets the first click back on a native control.
                        if !rt.window_focused() {
                            rt.window_focus(true);
                        }
                        rt.pointer_down(x, y);
                    }
                    ElementState::Released => {
                        rt.pointer_up(x, y);
                    }
                    _ => {}
                }
                self.sync_cursor(window);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => *y * 32.0,
                    MouseScrollDelta::PixelDelta(position) => position.y as f32 / scale,
                    _ => return,
                };
                self.ui
                    .runtime_mut()
                    .wheel(self.cursor.0, self.cursor.1, dy);
            }
            WindowEvent::Touch(t) => {
                let phase = match t.phase {
                    TouchPhase::Started => rune::TouchPhase::Started,
                    TouchPhase::Moved => rune::TouchPhase::Moved,
                    TouchPhase::Ended => rune::TouchPhase::Ended,
                    TouchPhase::Cancelled => rune::TouchPhase::Cancelled,
                    _ => return,
                };
                self.ui.runtime_mut().touch(
                    t.id,
                    phase,
                    t.location.x as f32 / scale,
                    t.location.y as f32 / scale,
                    self.clock.elapsed().as_secs_f64(),
                );
            }
            WindowEvent::ModifiersChanged(m) => {
                self.mods = Mods {
                    shift: m.shift_key(),
                    ctrl: m.control_key(),
                    cmd: m.control_key(),
                    alt: m.alt_key(),
                    logo: m.super_key(),
                };
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } if event.state == ElementState::Pressed => {
                let key = match &event.logical_key {
                    TaoKey::Tab => Key::Tab,
                    TaoKey::Enter => Key::Enter,
                    TaoKey::Escape => Key::Escape,
                    TaoKey::ArrowUp => Key::Up,
                    TaoKey::ArrowDown => Key::Down,
                    TaoKey::ArrowLeft => Key::Left,
                    TaoKey::ArrowRight => Key::Right,
                    TaoKey::Home => Key::Home,
                    TaoKey::End => Key::End,
                    TaoKey::PageUp => Key::PageUp,
                    TaoKey::PageDown => Key::PageDown,
                    TaoKey::Delete => Key::Delete,
                    TaoKey::Backspace => Key::Backspace,
                    TaoKey::Insert => Key::Insert,
                    TaoKey::Space => Key::Text(" ".into()),
                    TaoKey::Character(s) if self.mods.cmd && !self.mods.alt => {
                        let Some(c) = s.chars().next() else { return };
                        Key::Command(c.to_ascii_lowercase())
                    }
                    TaoKey::Character(s) => Key::Text((*s).to_string()),
                    _ => return,
                };
                let input = KeyEvent {
                    key,
                    mods: self.mods,
                };
                if event.repeat {
                    self.ui.runtime_mut().repeat_key(input);
                } else {
                    self.ui.runtime_mut().key(input);
                }
            }
            _ => return,
        }
        self.request_redraw();
    }
}
