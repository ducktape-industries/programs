use crate::Point;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Rect {
    pub const fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self { left, top, right, bottom }
    }
    pub fn from_xywh(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self::new(x, y, x + w, y + h)
    }
    pub fn from_wh(w: f32, h: f32) -> Self {
        Self::new(0., 0., w, h)
    }
    pub fn from_ltrb(l: f32, t: f32, r: f32, b: f32) -> Self {
        Self::new(l, t, r, b)
    }
    pub fn left(&self) -> f32 {
        self.left
    }
    pub fn top(&self) -> f32 {
        self.top
    }
    pub fn right(&self) -> f32 {
        self.right
    }
    pub fn bottom(&self) -> f32 {
        self.bottom
    }
    pub fn x(&self) -> f32 {
        self.left
    }
    pub fn y(&self) -> f32 {
        self.top
    }
    pub fn width(&self) -> f32 {
        self.right - self.left
    }
    pub fn height(&self) -> f32 {
        self.bottom - self.top
    }
    pub fn center_x(&self) -> f32 {
        (self.left + self.right) / 2.
    }
    pub fn center_y(&self) -> f32 {
        (self.top + self.bottom) / 2.
    }
    pub fn center(&self) -> Point {
        Point::new(self.center_x(), self.center_y())
    }
    pub fn is_empty(&self) -> bool {
        !(self.left < self.right && self.top < self.bottom)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RRect {
    rect: Rect,
    radii: [Point; 4],
}

impl RRect {
    pub fn new_rect(rect: impl AsRef<Rect>) -> Self {
        Self { rect: *rect.as_ref(), radii: [Point::default(); 4] }
    }
    pub fn new_rect_xy(rect: impl AsRef<Rect>, rx: f32, ry: f32) -> Self {
        Self::new_rect_radii(rect, &[Point::new(rx, ry); 4])
    }
    pub fn new_oval(rect: impl AsRef<Rect>) -> Self {
        let r = *rect.as_ref();
        Self::new_rect_xy(r, r.width() / 2., r.height() / 2.)
    }
    /// Where two corners of a side ask for more than it is long, as those of a pill do, every corner
    /// gets less by one and the same factor (Skia's `SkRRect::scaleRadii`).
    pub fn new_rect_radii(rect: impl AsRef<Rect>, radii: &[Point; 4]) -> Self {
        let rect = *rect.as_ref();
        let [tl, tr, br, bl] = *radii;
        let sides = [
            (rect.width(), tl.x + tr.x),
            (rect.width(), bl.x + br.x),
            (rect.height(), tl.y + bl.y),
            (rect.height(), tr.y + br.y),
        ];
        let asked_for = sides.iter().filter(|(long, asked)| asked > long);
        let fits = asked_for.fold(1_f32, |fits, (long, asked)| fits.min(long / asked));
        let radii = radii.map(|radius| Point::new(radius.x * fits, radius.y * fits));
        Self { rect, radii }
    }
    pub fn rect(&self) -> &Rect {
        &self.rect
    }
    pub fn radii(&self) -> &[Point; 4] {
        &self.radii
    }
    pub fn width(&self) -> f32 {
        self.rect.width()
    }
    pub fn height(&self) -> f32 {
        self.rect.height()
    }
}

impl AsRef<Rect> for Rect {
    fn as_ref(&self) -> &Rect {
        self
    }
}
