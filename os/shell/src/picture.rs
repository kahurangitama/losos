//! Settings > Display > Picture: the voltages and curves of the panel, with bars to judge them by. A change shows at once.
use crate::draw::*;
use crate::{Host, Screen, Shell};
use sc_abi::key;
use sc_hal::Picture;
use sc_nui::{icons, Obj, Ui};

const ROWS: [(Icon, &str); 4] = [
    (&icons::PALETTE_14, "Picture set"),
    (&icons::CONTRAST_14, "Contrast"),
    (&icons::SUN_14, "Middle tones"),
    (&icons::REFRESH_14, "Standard values"),
];

/// The steps from the middle to `value`, on a scale of `2 * STEPS + 1`, 80 px wide from (x, y) of `p`.
fn scale(p: Obj, x: i32, y: i32, value: i8) {
    p.texts_until(x - 4);
    for (i, step) in (-Picture::STEPS..=Picture::STEPS).enumerate() {
        let on = (value.min(0)..=value.max(0)).contains(&step);
        let (dy, h) = if step == 0 { (0, 14) } else { (3, 8) };
        p.rect(x + i as i32 * 9, y + dy, 7, h).fill(if on { accent() } else { raised() }, 1);
    }
}

impl Shell {
    /// Its value in the list of the display settings.
    pub(crate) fn picture_name(&self) -> &'static str {
        match self.picture {
            Picture { soft, contrast: 0, tones: 0 } => set_name(soft),
            _ => "Adjusted",
        }
    }

    pub(crate) fn picture_screen(&mut self, root: Obj) {
        const STEP: i32 = pick(15, 11);
        title(root, "Screen picture");
        // sixteen greys: the darkest and the lightest must all differ from their neighbours
        for i in 0..16 {
            root.rect(i * STEP, pick(48, 40), STEP, pick(40, 20)).fill(i as u32 * 0x111111, 0);
        }
        // the darkest eight and the lightest eight again, in steps of one level of the panel
        for i in 0..8 {
            root.rect(i * STEP, pick(88, 60), STEP, pick(18, 12)).fill(i as u32 * 0x080808, 0);
            root.rect((8 + i) * STEP, pick(88, 60), STEP, pick(18, 12)).fill(0xffffff - (7 - i as u32) * 0x080808, 0);
        }
        for (i, c) in [0xff0000, 0x00ff00, 0x0000ff, 0x00ffff, 0xff00ff, 0xffff00, 0xe0ac86, 0x8d5a3a].into_iter().enumerate() {
            root.rect(i as i32 * 2 * STEP, pick(106, 72), 2 * STEP, pick(26, 14)).fill(c, 0);
        }
        let l = self.make_list(root, pick(142, 88), BAR - pick(142, 88), row_h());
        for (i, &(ic, name)) in ROWS.iter().enumerate() {
            let r = row(l, i as i32 * row_h(), Some(ic), tr(name));
            match i {
                0 => row_value(r, tr(set_name(self.picture.soft)), true),
                1 => scale(r, WIDE - 94, (row_h() - 16) / 2, self.picture.contrast),
                2 => scale(r, WIDE - 94, (row_h() - 16) / 2, self.picture.tones),
                _ => {}
            }
            self.rows[i] = Some(r);
        }
        self.count = ROWS.len();
        softkeys(root, "Change", "Back");
    }

    pub(crate) fn picture_key<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16) {
        let d = match k {
            key::UP => return self.step(host, -1),
            key::DOWN => return self.step(host, 1),
            key::SOFT_R => return self.show_group(ui, host),
            key::LEFT => -1,
            key::RIGHT => 1,
            key::OK | key::SOFT_L | key::CALL => 0,
            _ => return,
        };
        let p = &mut self.picture;
        let turn = |v: i8| match d {
            // OK goes round, so that one key is enough
            0 if v == Picture::STEPS => -Picture::STEPS,
            0 => v + 1,
            _ => (v + d).clamp(-Picture::STEPS, Picture::STEPS),
        };
        match self.sel {
            0 => p.soft = !p.soft,
            1 => p.contrast = turn(p.contrast),
            2 => p.tones = turn(p.tones),
            _ if d == 0 => *p = Picture::default(),
            _ => return,
        }
        self.show(ui, host, Screen::Picture, self.sel)
    }
}

fn set_name(soft: bool) -> &'static str {
    if soft { "Softer" } else { "Factory" }
}
