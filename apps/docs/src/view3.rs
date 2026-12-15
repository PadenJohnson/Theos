//! A game's world in space, drawn: `game3d`'s things put on the 3D core's stage (`g3d`),
//! seen from the game's eye, and the picture handed to Bravo's paper.
//!
//! The stage is the one Theos's own 3D games and the Experiments are drawn on: a lamp, light
//! from all round, a shadow map, smooth edges, on every core, leaving out what there isn't
//! time for. A block's mesh is made once for each size there is.

use alloc::boxed::Box;
use alloc::vec::Vec;

use crate::g3d::mesh::Mesh;
use crate::g3d::stage::{self, pose, Look, Stage};
use crate::game::space::Space;
use crate::game::Form;
use crate::math::geom::Mat4;

pub struct View3 {
    stage: Box<Stage>,
    ball: Mesh,
    /// A block's mesh for each size asked for so far (to a hundredth).
    blocks: Vec<([i64; 3], Mesh)>,
    pictures: u64,
}

impl View3 {
    pub fn new() -> View3 {
        View3 { stage: Box::new(Stage::new()), ball: Mesh::sphere(14, 24), blocks: Vec::new(), pictures: 0 }
    }

    /// The world as it is now, into a picture `w` by `h` (`out`: its dots, a row after
    /// another).
    pub fn draw(&mut self, space: &Space, out: &mut [u32], w: usize, h: usize) {
        if w == 0 || h == 0 || out.len() < w * h {
            return;
        }
        let f = |p: [f64; 3]| [p[0] as f32, p[1] as f32, p[2] as f32];
        self.pictures += 1;
        self.stage.begin(w, h, self.pictures);
        let (eye, at) = space.view();
        let (eye, at) = (f(eye), f(at));
        let far = crate::g3d::math::length(crate::g3d::math::sub(at, eye)).max(1.0);
        self.stage.camera_range(eye, at, [0.0, 0.0, 1.0], 0.8, (far * 0.02).max(0.5), far * 20.0 + 2000.0);
        // A sky, paler towards the ground.
        self.stage.backdrop(0xA9CBEF, 0xE9EEF4);
        for d in space.draws() {
            let look = Look::plain(d.colour);
            match d.form {
                Form::Ball { radius } => {
                    let r = radius as f32;
                    self.stage.put(&self.ball, &pose(d.at, &d.turned).mul(&Mat4::scale([r, r, r])), &look);
                }
                Form::Solid { wide, deep, tall } => self.block(&d, [wide, deep, tall], &look),
                Form::Block { wide, tall } => self.block(&d, [wide, 1.0, tall], &look),
            }
        }
        self.stage.end();
        self.stage.show_into(out, w, h, 0, 0, 0);
    }

    fn block(&mut self, d: &crate::game::space::Draw3, size: [f64; 3], look: &Look) {
        let key = size.map(|v| (v * 100.0) as i64);
        let at = match self.blocks.iter().position(|b| b.0 == key) {
            Some(at) => at,
            None => {
                // (Its top edges cut a little, as far as a small block allows.)
                let least = size[0].min(size[1]).min(size[2]) as f32;
                self.blocks.push((key, stage::block(size[0] as f32, size[1] as f32, size[2] as f32, (least * 0.06).min(2.0))));
                if self.blocks.len() > 400 {
                    self.blocks.remove(0);
                    self.blocks.len() - 1
                } else {
                    self.blocks.len() - 1
                }
            }
        };
        // (The mesh stands on the table: half its height down puts its middle at the thing's.)
        let model = pose(d.at, &d.turned).mul(&Mat4::translate([0.0, 0.0, -(size[2] as f32) / 2.0]));
        self.stage.put(&self.blocks[at].1, &model, look);
    }
}
