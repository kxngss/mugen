//! The files of the model that reads formulas.

use super::model::Eyes;
use crate::app::model_download::{Model, Part};

/// TexTeller 3 by its authors, Apache License 2.0, made smaller by the ONNX community.
const FROM: &str = "https://huggingface.co/onnx-community/TexTeller3-ONNX/resolve/ed90c6164810242882ca90863bb85697a76f4841/onnx/";
const ENCODER: &str = "encoder_model_q4f16.onnx";
const DECODER: &str = "decoder_model_merged_q4f16.onnx";

pub static MODEL: Model = Model::new(
    ["math reader", "texteller 3"],
    &[
        Part {
            from: FROM,
            name: ENCODER,
            size: 49_751_260,
            sum: "c42190515ffcd4a728a1abee4dc8d4636b62f782fd823294d2861434a7f7d0eb",
        },
        Part {
            from: FROM,
            name: DECODER,
            size: 152_805_414,
            sum: "1961768786dfe44227c8b8ccd4951cb300eb546c89d64070ab282285c30cf9ca",
        },
    ],
);

/// Opens the model.
pub fn open() -> Result<Eyes, String> {
    MODEL.open(|folder| Eyes::open(&folder.join(ENCODER), &folder.join(DECODER)))
}
