use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use llama_cpp_2::context::LlamaContext;
use llama_cpp_2::model::LlamaModel;
use llama_cpp_2::mtmd::{
    MtmdBitmap, MtmdContext, MtmdContextParams, MtmdInputChunkType, MtmdInputChunks, MtmdInputText,
};
use llama_cpp_2::token::LlamaToken;

use super::Photo;
use super::graphics::Place;

pub const SIGHT: u32 = if cfg!(target_os = "android") { 512 } else { 1024 };
const BROKEN: &str =
    "The photo part of this model couldn't be opened. Delete the model and download it again, or choose a different one.";

pub fn marker() -> &'static str {
    static MARKER: OnceLock<String> = OnceLock::new();
    MARKER.get_or_init(|| format!("<orryn-photo-{}>", uuid::Uuid::new_v4().simple()))
}

pub fn placed(text: &str, photos: &[Photo]) -> String {
    marker().repeat(photos.len()) + text
}

pub struct Look {
    chunks: MtmdInputChunks,
    pub mark: LlamaToken,
    pub places: usize,
    pub cells: usize,
}

pub struct Eyes {
    pub path: PathBuf,
    sight: MtmdContext,
    seen: Vec<(String, Arc<Look>)>,
}

fn mark(id: &str) -> LlamaToken {
    let sum = id.bytes().fold(0x811c_9dc5_u32, |sum, byte| (sum ^ u32::from(byte)).wrapping_mul(0x0100_0193));
    LlamaToken(-2 - (sum >> 2) as i32)
}

impl Eyes {
    pub fn open(path: &Path, model: &LlamaModel, threads: i32, place: Place) -> Result<Self, String> {
        let size = std::fs::metadata(path).map_or(0, |file| file.len());
        let params = MtmdContextParams {
            use_gpu: place.takes(size),
            print_timings: false,
            n_threads: threads,
            media_marker: CString::new(marker()).map_err(|e| e.to_string())?,
            image_max_tokens: SIGHT as i32,
            ..MtmdContextParams::default()
        };
        let sight = MtmdContext::init_from_file(&path.to_string_lossy(), model, &params)
            .ok()
            .filter(MtmdContext::support_vision)
            .ok_or(BROKEN)?;
        Ok(Self { path: path.to_path_buf(), sight, seen: Vec::new() })
    }

    pub fn look(&mut self, photo: &Photo) -> Result<Arc<Look>, String> {
        if let Some((_, look)) = self.seen.iter().find(|(id, _)| *id == photo.id) {
            return Ok(look.clone());
        }
        let picture = MtmdBitmap::from_buffer(&self.sight, &photo.bytes, false)
            .map_err(|_| "This photo couldn't be opened. Attach it again.")?;
        let text = MtmdInputText { text: marker().into(), add_special: false, parse_special: true };
        let chunks = self
            .sight
            .tokenize(text, &[&picture])
            .map_err(|e| format!("This photo couldn't be prepared: {e}"))?;
        let whole = self.sight.decode_use_non_causal();
        let wide = (0..chunks.len())
            .filter_map(|at| chunks.get(at))
            .any(|part| part.chunk_type() != MtmdInputChunkType::Text && part.n_tokens() > SIGHT as usize);
        if whole && wide {
            return Err("This photo is too detailed for this model. Crop it and attach it again.".into());
        }
        let look = Arc::new(Look {
            mark: mark(&photo.id),
            places: usize::try_from(chunks.total_positions()).unwrap_or(0),
            cells: chunks.total_tokens(),
            chunks,
        });
        self.seen.push((photo.id.clone(), look.clone()));
        Ok(look)
    }

    pub fn read(&mut self, look: &Look, ctx: &mut LlamaContext, from: usize) -> Result<(), String> {
        let end = look
            .chunks
            .eval_chunks(&mut self.sight, ctx, from as i32, 0, SIGHT as i32, false)
            .map_err(|e| format!("The photo could not be read: {e}"))?;
        if end as usize == from + look.places { Ok(()) } else { Err("The photo could not be read whole.".into()) }
    }
}
