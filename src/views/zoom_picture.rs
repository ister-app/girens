//! A picture that fits its place and that can be looked at closer: with
//! two fingers, a double click, or Ctrl and the wheel; and then be moved.

use gtk::{gdk, glib, graphene, gsk};
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use std::cell::{Cell, RefCell};

/// How close a picture can be looked at.
const CLOSEST: f64 = 8.0;
/// What a double click makes of a picture that fits.
const CLOSER: f64 = 2.5;
/// One step of the wheel or of a key.
const STEP: f64 = 1.25;
/// How far one step of the wheel moves a picture that is looked at closer.
const WHEEL: f64 = 60.0;
/// How far a pointer goes before it moves the picture: less is a click.
const DRAG: f64 = 6.0;

/// How a picture is to be turned to stand upright: a number as cameras
/// write it (the orientation of EXIF), 1 for not at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Orientation(u8);

impl Default for Orientation {
    fn default() -> Self {
        Self(1)
    }
}

impl Orientation {
    /// What the JPEG file that starts with `bytes` says of itself.
    pub fn of_jpeg(bytes: &[u8]) -> Self {
        Self::read(bytes).unwrap_or_default()
    }

    fn read(bytes: &[u8]) -> Option<Self> {
        let mut rest = bytes.strip_prefix(&[0xff, 0xd8])?;
        // The parts before the picture itself, each with its length.
        while let [0xff, kind, high, low, ..] = *rest {
            if kind == 0xda {
                return None;
            }
            let length = usize::from(u16::from_be_bytes([high, low]));
            let part = rest.get(4..2 + length)?;
            if let (0xe1, Some(tiff)) = (kind, part.strip_prefix(b"Exif\0\0")) {
                return Self::of_tiff(tiff);
            }
            rest = rest.get(2 + length..)?;
        }
        None
    }

    fn of_tiff(tiff: &[u8]) -> Option<Self> {
        let little = match tiff.get(..2)? {
            b"II" => true,
            b"MM" => false,
            _ => return None,
        };
        let short = |at: usize| -> Option<u16> {
            let pair = tiff.get(at..at.checked_add(2)?)?.try_into().ok()?;
            Some(if little { u16::from_le_bytes(pair) } else { u16::from_be_bytes(pair) })
        };
        let (first, second) = (usize::from(short(4)?), usize::from(short(6)?));
        let start = if little { first | second << 16 } else { first << 16 | second };
        (0..usize::from(short(start)?))
            .map(|index| start + 2 + index * 12)
            .find(|entry| short(*entry) == Some(0x0112))
            .and_then(|entry| short(entry + 8))
            .filter(|value| (1..=8).contains(value))
            .map(|value| Self(value as u8))
    }

    fn sideways(self) -> bool {
        self.0 >= 5
    }

    /// Whether the picture is mirrored, and then turned by how many degrees
    /// clockwise.
    fn turn(self) -> (bool, f32) {
        match self.0 {
            2 => (true, 0.0),
            3 => (false, 180.0),
            4 => (true, 180.0),
            5 => (true, 270.0),
            6 => (false, 90.0),
            7 => (true, 90.0),
            8 => (false, 270.0),
            _ => (false, 0.0),
        }
    }
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct ZoomPicture {
        pub texture: RefCell<Option<gdk::Texture>>,
        pub orientation: Cell<Orientation>,
        /// 1 when the picture fits its place.
        pub zoom: Cell<f64>,
        /// Where the middle of the picture is, from the middle of its place.
        pub moved: Cell<(f64, f64)>,
        pub pointer: Cell<Option<(f64, f64)>>,
        pub on_change: RefCell<Option<Box<dyn Fn()>>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ZoomPicture {
        const NAME: &'static str = "GirensZoomPicture";
        type Type = super::ZoomPicture;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for ZoomPicture {
        fn constructed(&self) {
            self.parent_constructed();
            self.zoom.set(1.0);
            let widget = self.obj();
            widget.set_overflow(gtk::Overflow::Hidden);
            widget.add_gestures();
        }
    }

    impl WidgetImpl for ZoomPicture {
        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            self.parent_size_allocate(width, height, baseline);
            let widget = self.obj();
            self.moved.set(widget.within(self.moved.get()));
            widget.changed();
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let texture = self.texture.borrow();
            let (Some(texture), Some((width, height))) = (texture.as_ref(), self.obj().shown_size())
            else {
                return;
            };
            let widget = self.obj();
            let (x, y) = self.moved.get();
            snapshot.translate(&graphene::Point::new(
                (f64::from(widget.width()) / 2.0 + x) as f32,
                (f64::from(widget.height()) / 2.0 + y) as f32,
            ));
            let orientation = self.orientation.get();
            let (mirrored, degrees) = orientation.turn();
            snapshot.rotate(degrees);
            if mirrored {
                snapshot.scale(-1.0, 1.0);
            }
            // As the file has it: before it is turned.
            let (width, height) = if orientation.sideways() {
                (height as f32, width as f32)
            } else {
                (width as f32, height as f32)
            };
            snapshot.append_scaled_texture(
                texture,
                gsk::ScalingFilter::Trilinear,
                &graphene::Rect::new(-width / 2.0, -height / 2.0, width, height),
            );
        }
    }
}

glib::wrapper! {
    pub struct ZoomPicture(ObjectSubclass<imp::ZoomPicture>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for ZoomPicture {
    fn default() -> Self {
        glib::Object::builder()
            .property("hexpand", true)
            .property("vexpand", true)
            .build()
    }
}

impl ZoomPicture {
    /// Shows `texture`, turned as `orientation` says; how close it is
    /// looked at stays as it was.
    pub fn set_texture(&self, texture: &gdk::Texture, orientation: Orientation) {
        let imp = self.imp();
        imp.texture.replace(Some(texture.clone()));
        imp.orientation.set(orientation);
        imp.moved.set(self.within(imp.moved.get()));
        self.queue_draw();
    }

    /// The pixels the picture in view has from left to right, upright.
    pub fn texture_width(&self) -> f64 {
        self.upright().map_or(0.0, |(width, _)| width)
    }

    /// The pixels of the screen the whole picture takes from left to right,
    /// also those that are out of view.
    pub fn shown_width(&self) -> f64 {
        self.shown_size()
            .map_or(0.0, |(width, _)| width * f64::from(self.scale_factor()))
    }

    pub fn is_zoomed(&self) -> bool {
        self.imp().zoom.get() > 1.0
    }

    /// `callback` is called when the picture takes another size on screen.
    pub fn connect_size_changed(&self, callback: impl Fn() + 'static) {
        self.imp().on_change.replace(Some(Box::new(callback)));
    }

    /// Lets the picture fit its place again.
    pub fn fit(&self) {
        self.zoom_to(1.0, None);
    }

    pub fn zoom_in(&self) {
        self.zoom_to(self.imp().zoom.get() * STEP, None);
    }

    pub fn zoom_out(&self) {
        self.zoom_to(self.imp().zoom.get() / STEP, None);
    }

    fn changed(&self) {
        if let Some(callback) = self.imp().on_change.borrow().as_ref() {
            callback();
        }
    }

    fn upright(&self) -> Option<(f64, f64)> {
        let texture = self.imp().texture.borrow();
        let texture = texture.as_ref()?;
        let (width, height) = (f64::from(texture.width()), f64::from(texture.height()));
        Some(if self.imp().orientation.get().sideways() {
            (height, width)
        } else {
            (width, height)
        })
    }

    /// Width and height of the whole picture as it is looked at now.
    fn shown_size(&self) -> Option<(f64, f64)> {
        let (width, height) = self.upright()?;
        let fit = (f64::from(self.width()) / width).min(f64::from(self.height()) / height);
        let scale = fit * self.imp().zoom.get();
        (scale > 0.0).then_some((width * scale, height * scale))
    }

    /// `moved`, or the nearest to it that leaves no room beside the picture.
    fn within(&self, moved: (f64, f64)) -> (f64, f64) {
        let (width, height) = self.shown_size().unwrap_or_default();
        let limit = |moved: f64, shown: f64, room: i32| {
            let reach = ((shown - f64::from(room)) / 2.0).max(0.0);
            moved.clamp(-reach, reach)
        };
        (limit(moved.0, width, self.width()), limit(moved.1, height, self.height()))
    }

    fn move_to(&self, moved: (f64, f64)) {
        self.imp().moved.set(self.within(moved));
        self.queue_draw();
    }

    /// Looks `zoom` times as close as when the picture fits; what is at
    /// `around` (or in the middle) stays there.
    fn zoom_to(&self, zoom: f64, around: Option<(f64, f64)>) {
        let imp = self.imp();
        let (before, zoom) = (imp.zoom.get(), zoom.clamp(1.0, CLOSEST));
        // A step back that ends just short of the whole goes all the way.
        let zoom = if zoom < 1.02 { 1.0 } else { zoom };
        let (middle_x, middle_y) = (f64::from(self.width()) / 2.0, f64::from(self.height()) / 2.0);
        let (x, y) = around.map_or((0.0, 0.0), |(x, y)| (x - middle_x, y - middle_y));
        let (moved_x, moved_y) = imp.moved.get();
        let ratio = zoom / before;
        imp.zoom.set(zoom);
        self.move_to((x - (x - moved_x) * ratio, y - (y - moved_y) * ratio));
        if zoom != before {
            self.changed();
        }
    }

    fn add_gestures(&self) {
        let motion = gtk::EventControllerMotion::new();
        motion.connect_motion(glib::clone!(
            #[weak(rename_to = picture)]
            self,
            move |_, x, y| picture.imp().pointer.set(Some((x, y)))
        ));
        motion.connect_leave(glib::clone!(
            #[weak(rename_to = picture)]
            self,
            move |_| picture.imp().pointer.set(None)
        ));
        self.add_controller(motion);

        let click = gtk::GestureClick::new();
        click.connect_pressed(glib::clone!(
            #[weak(rename_to = picture)]
            self,
            move |_, presses, x, y| {
                if presses == 2 {
                    let zoom = if picture.is_zoomed() { 1.0 } else { CLOSER };
                    picture.zoom_to(zoom, Some((x, y)));
                }
            }
        ));
        self.add_controller(click);

        let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        scroll.connect_scroll(glib::clone!(
            #[weak(rename_to = picture)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |scroll, dx, dy| {
                // A wheel tells steps, a touchpad pixels.
                let steps = match scroll.unit() {
                    gdk::ScrollUnit::Surface => 1.0 / WHEEL,
                    _ => 1.0,
                };
                if scroll.current_event_state().contains(gdk::ModifierType::CONTROL_MASK) {
                    let zoom = picture.imp().zoom.get() * STEP.powf(-dy * steps);
                    picture.zoom_to(zoom, picture.imp().pointer.get());
                } else if picture.is_zoomed() {
                    let (x, y) = picture.imp().moved.get();
                    picture.move_to((x - dx * steps * WHEEL, y - dy * steps * WHEEL));
                } else {
                    return glib::Propagation::Proceed;
                }
                glib::Propagation::Stop
            }
        ));
        self.add_controller(scroll);

        let started = std::rc::Rc::new(Cell::new((0.0, 0.0)));
        let drag = gtk::GestureDrag::new();
        drag.connect_drag_begin(glib::clone!(
            #[weak(rename_to = picture)]
            self,
            #[strong]
            started,
            move |_, _, _| started.set(picture.imp().moved.get())
        ));
        drag.connect_drag_update(glib::clone!(
            #[weak(rename_to = picture)]
            self,
            move |drag, x, y| {
                // One finger on a picture that fits is for the page.
                if !picture.is_zoomed() || x.hypot(y) < DRAG {
                    return;
                }
                drag.set_state(gtk::EventSequenceState::Claimed);
                let (from_x, from_y) = started.get();
                picture.move_to((from_x + x, from_y + y));
            }
        ));
        self.add_controller(drag);

        let before = std::rc::Rc::new(Cell::new(1.0));
        let pinch = gtk::GestureZoom::new();
        pinch.connect_begin(glib::clone!(
            #[weak(rename_to = picture)]
            self,
            #[strong]
            before,
            move |pinch, _| {
                pinch.set_state(gtk::EventSequenceState::Claimed);
                before.set(picture.imp().zoom.get());
            }
        ));
        pinch.connect_scale_changed(glib::clone!(
            #[weak(rename_to = picture)]
            self,
            move |pinch, scale| {
                picture.zoom_to(before.get() * scale, pinch.bounding_box_center());
            }
        ));
        self.add_controller(pinch);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The start of a JPEG with `orientation`, after a part of another kind.
    fn jpeg(orientation: u16, little: bool) -> Vec<u8> {
        let short = |value: u16| if little { value.to_le_bytes() } else { value.to_be_bytes() };
        let long = |value: u32| if little { value.to_le_bytes() } else { value.to_be_bytes() };
        let mut tiff = if little { b"II".to_vec() } else { b"MM".to_vec() };
        tiff.extend(short(42));
        tiff.extend(long(8));
        tiff.extend(short(2));
        for (tag, value) in [(0x0100, 7), (0x0112, orientation)] {
            tiff.extend(short(tag));
            tiff.extend(short(3));
            tiff.extend(long(1));
            tiff.extend(short(value));
            tiff.extend([0, 0]);
        }
        let mut file = vec![0xff, 0xd8, 0xff, 0xe0, 0, 4, 1, 2, 0xff, 0xe1];
        file.extend((tiff.len() as u16 + 8).to_be_bytes());
        file.extend(b"Exif\0\0");
        file.extend(tiff);
        file
    }

    #[test]
    fn a_photo_tells_how_it_was_held() {
        for little in [false, true] {
            assert_eq!(Orientation::of_jpeg(&jpeg(6, little)), Orientation(6));
            assert!(Orientation::of_jpeg(&jpeg(6, little)).sideways());
            assert_eq!(Orientation::of_jpeg(&jpeg(9, little)), Orientation(1));
        }
    }

    #[test]
    fn a_file_that_ends_early_or_is_something_else_is_upright() {
        let whole = jpeg(6, false);
        for end in 0..whole.len() {
            assert_eq!(Orientation::of_jpeg(&whole[..end]), Orientation(1), "{end}");
        }
        assert_eq!(Orientation::of_jpeg(b"\x89PNG\r\n\x1a\n"), Orientation(1));
    }
}
