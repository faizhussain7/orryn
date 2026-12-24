#define WHISPER_VERSION "1.9.6"

#include "whisper.cpp"

whisper_aneforge_context * whisper_aneforge_init(const char *) { return nullptr; }
void whisper_aneforge_encode(whisper_aneforge_context *, int64_t, int64_t, const float *, float *) {}
void whisper_aneforge_free(whisper_aneforge_context *) {}

static void orryn_ear_quiet(ggml_log_level, const char *, void *) {}

extern "C" {

whisper_context * orryn_ear_open(const char * path, bool gpu) {
    whisper_log_set(orryn_ear_quiet, nullptr);
    whisper_context_params params = whisper_context_default_params();
    params.use_gpu = gpu;
    params.flash_attn = true;
    return whisper_init_from_file_with_params(path, params);
}

bool orryn_ear_take_in(whisper_context * ear, const float * samples, int count, int window, int threads) {
    ear->state->exp_n_audio_ctx = window;
    return whisper_pcm_to_mel(ear, samples, count, threads) == 0 && whisper_encode(ear, 0, threads) == 0;
}

}
