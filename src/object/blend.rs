//! How an object mixes with what lies under it, and the passes and the shader that do it.

use crate::tools::field::choices;
use rune::{BlendMode, El, ElementShader, ShaderSpec, el};
use std::cell::OnceCell;

choices!(
    /// How an object mixes with what lies under it.
    Blend { Normal = "Normal", Multiply = "Multiply", Screen = "Screen", Add = "Add", Lighten = "Lighten", Darken = "Darken", HardLight = "Hard light" }
);

/// What of a layer goes into one pass of `Blend::passes`, as `blend.wgsl` knows it.
#[derive(Clone, Copy)]
pub(super) enum Pass {
    /// All of it as it is.
    Whole,
    /// Its outline in this grey.
    Under(f32),
    Darker,
    Dark,
    Light,
}

impl Blend {
    pub fn name(self) -> &'static str {
        crate::interface::i18n::label(Self::NAMES[self as usize])
    }

    /// How a layer is drawn to mix this way, one after the other. `bare` tells that there may be
    /// nothing under it, where what darkens would otherwise turn black.
    pub(super) fn passes(self, bare: bool) -> Vec<(BlendMode, Pass)> {
        let (under, rest): (_, &[_]) = match self {
            Self::Normal => (None, &[(BlendMode::Normal, Pass::Whole)]),
            Self::Multiply => (Some(1.0), &[(BlendMode::Multiply, Pass::Whole)]),
            Self::Screen => (None, &[(BlendMode::Screen, Pass::Whole)]),
            Self::Add => (None, &[(BlendMode::PlusLighter, Pass::Whole)]),
            Self::Lighten => (None, &[(BlendMode::Lighten, Pass::Whole)]),
            Self::Darken => (Some(1.0), &[(BlendMode::Darken, Pass::Darker)]),
            Self::HardLight => (
                Some(0.5),
                &[
                    (BlendMode::Multiply, Pass::Dark),
                    (BlendMode::Screen, Pass::Light),
                ],
            ),
        };
        let under = under.filter(|_| bare);
        let under = under.map(|grey| (BlendMode::DstOver, Pass::Under(grey)));
        under.into_iter().chain(rest.iter().copied()).collect()
    }
}

/// The shader of the passes, compiled before it is first drawn with.
pub fn blend_spec() -> ShaderSpec {
    thread_local! {
        static SPEC: OnceCell<ShaderSpec> = const { OnceCell::new() };
    }
    SPEC.with(|spec| {
        spec.get_or_init(|| ShaderSpec::new(include_str!("blend.wgsl")))
            .clone()
    })
}

/// `drawn`, which is as large as the box left, top, width and height, on what lies under it.
/// `bare` is as in `Blend::passes`.
pub fn laid([x, y, w, h]: [f32; 4], drawn: El, opacity: f32, blend: Blend, bare: bool) -> El {
    let sheet = || {
        el().absolute(0.0, 0.0)
            .size(w, h)
            .clip_rounded(0.0)
            .instant_changes()
    };
    let faded = |layer: El| {
        if opacity < 1.0 {
            layer.layer_opacity(opacity)
        } else {
            layer
        }
    };
    let passes = blend.passes(bare);
    if let [(mode, Pass::Whole)] = passes[..] {
        let layer = faded(sheet().absolute(x, y).child(drawn));
        return if mode == BlendMode::Normal {
            layer
        } else {
            layer.blend_mode(mode)
        };
    }
    let pass = |(mode, pass)| {
        let layer = faded(sheet().child(drawn.clone()));
        let [kind, grey] = match pass {
            Pass::Whole => return layer.blend_mode(mode),
            Pass::Under(grey) => [0.0, grey],
            Pass::Darker => [1.0, 0.0],
            Pass::Dark => [2.0, 0.0],
            Pass::Light => [3.0, 0.0],
        };
        sheet()
            .shader(ElementShader::new(blend_spec()).uniform_vec4([kind, grey, 0.0, 0.0]))
            .blend_mode(mode)
            .child(layer)
    };
    el().absolute(x, y)
        .size(w, h)
        .instant_changes()
        .children(passes.into_iter().map(pass))
}
