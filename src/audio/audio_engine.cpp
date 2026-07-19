#include "koa/audio/audio_engine.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <exception>
#include <iomanip>
#include <numbers>
#include <random>
#include <sstream>
#include <string_view>
#include <utility>
#include <vector>

#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <mmdeviceapi.h>
#include <xaudio2.h>
#endif

namespace koa::audio {
namespace {

constexpr std::uint32_t kSampleRate = 44100;
constexpr float kTau = std::numbers::pi_v<float> * 2.0f;

float clampVolume(float value) noexcept {
  if (!std::isfinite(value)) return 0.0f;
  return std::clamp(value, 0.0f, 1.0f);
}

VolumeSettings sanitized(VolumeSettings value) noexcept {
  value.master = clampVolume(value.master);
  value.music = clampVolume(value.music);
  value.ambient = clampVolume(value.ambient);
  value.effects = clampVolume(value.effects);
  value.ui = clampVolume(value.ui);
  return value;
}

std::int16_t pcm(float sample) noexcept {
  return static_cast<std::int16_t>(std::lround(std::clamp(sample, -1.0f, 1.0f) * 32760.0f));
}

std::vector<std::int16_t> synthTone(float seconds, float baseHz, float brightness,
                                    std::uint32_t seed, bool descending) {
  const std::size_t count = static_cast<std::size_t>(seconds * static_cast<float>(kSampleRate));
  std::vector<std::int16_t> out(count);
  std::minstd_rand rng(seed);
  float filteredNoise = 0.0f;
  for (std::size_t i = 0; i < count; ++i) {
    const float t = static_cast<float>(i) / static_cast<float>(kSampleRate);
    const float u = static_cast<float>(i) / static_cast<float>(std::max<std::size_t>(1, count - 1));
    const float frequency = baseHz * (descending ? (1.10f - 0.34f * u) : (0.91f + 0.23f * u));
    const float phase = kTau * frequency * t;
    const float rawNoise = static_cast<float>(static_cast<int>(rng() & 65535u) - 32768) / 32768.0f;
    filteredNoise += (rawNoise - filteredNoise) * (0.08f + brightness * 0.20f);
    const float attack = std::min(1.0f, t * 65.0f);
    const float envelope = attack * std::pow(std::max(0.0f, 1.0f - u), 2.2f);
    const float tonal = std::sin(phase) * 0.44f + std::sin(phase * 1.997f) * 0.15f;
    out[i] = pcm((tonal * (1.0f - brightness * 0.48f) + filteredNoise * brightness) * envelope * 0.74f);
  }
  return out;
}

std::vector<std::int16_t> synthWind(float seconds, std::uint32_t seed, bool rain) {
  const std::size_t count = static_cast<std::size_t>(seconds * static_cast<float>(kSampleRate));
  std::vector<std::int16_t> out(count * 2);
  std::minstd_rand rng(seed);
  std::array<float, 2> low{};
  std::array<float, 2> high{};
  for (std::size_t i = 0; i < count; ++i) {
    const float t = static_cast<float>(i) / static_cast<float>(kSampleRate);
    const float seam = std::sin(std::numbers::pi_v<float> *
      static_cast<float>(i) / static_cast<float>(std::max<std::size_t>(1, count - 1)));
    for (int channel = 0; channel < 2; ++channel) {
      const float noise = static_cast<float>(static_cast<int>(rng() & 65535u) - 32768) / 32768.0f;
      low[channel] += (noise - low[channel]) * (rain ? 0.18f : 0.018f);
      high[channel] += (noise - high[channel]) * (rain ? 0.56f : 0.075f);
      const float gust = 0.56f + 0.24f * std::sin(t * (rain ? 2.7f : 0.37f) + channel * 1.9f);
      const float sample = rain ? (high[channel] - low[channel] * 0.28f) * 0.28f
                                : low[channel] * gust * 0.48f;
      out[i * 2 + static_cast<std::size_t>(channel)] = pcm(sample * seam);
    }
  }
  return out;
}

std::vector<std::int16_t> synthMusic(float seconds) {
  const std::size_t count = static_cast<std::size_t>(seconds * static_cast<float>(kSampleRate));
  std::vector<std::int16_t> out(count * 2);
  constexpr std::array<float, 5> notes{146.83f, 196.00f, 220.00f, 293.66f, 329.63f};
  for (std::size_t i = 0; i < count; ++i) {
    const float t = static_cast<float>(i) / static_cast<float>(kSampleRate);
    const float loopPhase = t / seconds;
    const float fade = std::sin(std::numbers::pi_v<float> * std::clamp(loopPhase, 0.0f, 1.0f));
    float pad = 0.0f;
    for (std::size_t n = 0; n < notes.size(); ++n) {
      const float movement = 1.0f + 0.0025f * std::sin(t * (0.11f + static_cast<float>(n) * 0.017f));
      pad += std::sin(kTau * notes[n] * movement * t + static_cast<float>(n) * 0.7f) /
             static_cast<float>(notes.size());
    }
    const float bellPhase = std::fmod(t, 4.0f);
    const float bell = std::sin(kTau * 587.33f * bellPhase) * std::exp(-bellPhase * 2.5f) * 0.12f;
    const float value = (pad * 0.15f + bell) * (0.70f + fade * 0.30f);
    out[i * 2] = pcm(value * 0.98f);
    out[i * 2 + 1] = pcm(value * 1.02f);
  }
  return out;
}

#ifdef _WIN32
std::string hresultDescription(HRESULT result) {
  std::ostringstream message;
  message << "HRESULT 0x" << std::hex << std::uppercase << std::setw(8)
          << std::setfill('0') << static_cast<std::uint32_t>(result);

  std::string_view known;
  switch (result) {
  case CO_E_NOTINITIALIZED:
    known = "COM was not initialized on this thread";
    break;
  case RPC_E_CHANGED_MODE:
    known = "COM is already initialized with a different apartment model";
    break;
  case XAUDIO2_E_DEVICE_INVALIDATED:
    known = "the audio output device was invalidated";
    break;
  case E_ACCESSDENIED:
    known = "audio device access was denied";
    break;
  case E_INVALIDARG:
    known = "an invalid audio parameter was supplied";
    break;
  case E_OUTOFMEMORY:
    known = "not enough memory was available for audio";
    break;
  default:
    break;
  }
  if (!known.empty()) {
    message << " (" << known << ')';
    return message.str();
  }

  wchar_t* wideText = nullptr;
  const DWORD chars = FormatMessageW(
    FORMAT_MESSAGE_ALLOCATE_BUFFER | FORMAT_MESSAGE_FROM_SYSTEM | FORMAT_MESSAGE_IGNORE_INSERTS,
    nullptr, static_cast<DWORD>(result), 0, reinterpret_cast<wchar_t*>(&wideText), 0, nullptr);
  if (chars != 0 && wideText) {
    std::size_t length = chars;
    while (length > 0 && (wideText[length - 1] == L'\r' || wideText[length - 1] == L'\n' ||
                          wideText[length - 1] == L' ')) --length;
    wideText[length] = L'\0';
    const int bytes = WideCharToMultiByte(CP_UTF8, 0, wideText, -1, nullptr, 0, nullptr, nullptr);
    if (bytes > 1) {
      std::string utf8(static_cast<std::size_t>(bytes), '\0');
      WideCharToMultiByte(CP_UTF8, 0, wideText, -1, utf8.data(), bytes, nullptr, nullptr);
      utf8.pop_back();
      message << " (" << utf8 << ')';
    }
    LocalFree(wideText);
  }
  return message.str();
}

struct ActiveAudioEndpoints {
  std::vector<std::wstring> ids;
  HRESULT result{S_OK};
};

ActiveAudioEndpoints enumerateActiveAudioEndpoints() {
  ActiveAudioEndpoints endpoints;
  IMMDeviceEnumerator* enumerator = nullptr;
  endpoints.result = CoCreateInstance(__uuidof(MMDeviceEnumerator), nullptr, CLSCTX_INPROC_SERVER,
                                      __uuidof(IMMDeviceEnumerator),
                                      reinterpret_cast<void**>(&enumerator));
  if (FAILED(endpoints.result) || !enumerator) return endpoints;

  IMMDeviceCollection* collection = nullptr;
  endpoints.result = enumerator->EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE, &collection);
  enumerator->Release();
  if (FAILED(endpoints.result) || !collection) return endpoints;

  UINT count = 0;
  endpoints.result = collection->GetCount(&count);
  if (SUCCEEDED(endpoints.result)) {
    endpoints.ids.reserve(count);
    for (UINT index = 0; index < count; ++index) {
      IMMDevice* device = nullptr;
      HRESULT itemResult = collection->Item(index, &device);
      if (FAILED(itemResult) || !device) {
        endpoints.result = itemResult;
        continue;
      }
      wchar_t* id = nullptr;
      itemResult = device->GetId(&id);
      device->Release();
      if (SUCCEEDED(itemResult) && id) endpoints.ids.emplace_back(id);
      if (id) CoTaskMemFree(id);
      if (FAILED(itemResult)) endpoints.result = itemResult;
    }
  }
  collection->Release();
  return endpoints;
}
#endif

} // namespace

struct AudioEngine::Impl {
  VolumeSettings volumes{};
  bool paused{};
  float rainTarget{};
  float windTarget{0.25f};
  float rainLevel{};
  float windLevel{0.25f};
#ifdef _WIN32
  bool comReady{};
  bool ownsComInitialization{};
  IXAudio2* engine{};
  IXAudio2MasteringVoice* mastering{};
  struct Voice {
    IXAudio2SourceVoice* source{};
    std::vector<std::int16_t> samples;
    bool stereo{};
    bool loop{};
    float gain{1.0f};
  };
  Voice uiConfirm, uiBack;
  std::array<Voice, 16> blockVoices{};
  Voice wind, rain, music;

  static WAVEFORMATEX format(bool stereo) {
    WAVEFORMATEX value{};
    value.wFormatTag = WAVE_FORMAT_PCM;
    value.nChannels = stereo ? 2 : 1;
    value.nSamplesPerSec = kSampleRate;
    value.wBitsPerSample = 16;
    value.nBlockAlign = static_cast<WORD>(value.nChannels * value.wBitsPerSample / 8);
    value.nAvgBytesPerSec = value.nSamplesPerSec * value.nBlockAlign;
    return value;
  }

  HRESULT createVoice(Voice& voice, std::vector<std::int16_t> samples, bool stereo,
                      bool loop, float gain) {
    voice.samples = std::move(samples);
    voice.stereo = stereo;
    voice.loop = loop;
    voice.gain = gain;
    auto wave = format(stereo);
    HRESULT result = engine->CreateSourceVoice(&voice.source, &wave);
    if (FAILED(result)) {
      destroy(voice);
      return result;
    }
    XAUDIO2_BUFFER buffer{};
    buffer.AudioBytes = static_cast<UINT32>(voice.samples.size() * sizeof(std::int16_t));
    buffer.pAudioData = reinterpret_cast<const BYTE*>(voice.samples.data());
    buffer.Flags = XAUDIO2_END_OF_STREAM;
    buffer.LoopCount = loop ? XAUDIO2_LOOP_INFINITE : 0;
    result = voice.source->SubmitSourceBuffer(&buffer);
    if (FAILED(result)) {
      destroy(voice);
      return result;
    }
    result = voice.source->SetVolume(gain);
    if (FAILED(result)) {
      destroy(voice);
      return result;
    }
    if (loop) {
      result = voice.source->Start();
      if (FAILED(result)) {
        destroy(voice);
        return result;
      }
    }
    return S_OK;
  }

  static void replay(Voice& voice, float gain) noexcept {
    if (!voice.source || voice.samples.empty()) return;
    voice.source->Stop();
    voice.source->FlushSourceBuffers();
    XAUDIO2_BUFFER buffer{};
    buffer.AudioBytes = static_cast<UINT32>(voice.samples.size() * sizeof(std::int16_t));
    buffer.pAudioData = reinterpret_cast<const BYTE*>(voice.samples.data());
    buffer.Flags = XAUDIO2_END_OF_STREAM;
    voice.source->SetVolume(std::max(0.0f, gain * voice.gain));
    if (SUCCEEDED(voice.source->SubmitSourceBuffer(&buffer))) voice.source->Start();
  }

  static void destroy(Voice& voice) noexcept {
    if (voice.source) voice.source->DestroyVoice();
    voice.source = nullptr;
    voice.samples.clear();
  }

  void shutdownAudio() noexcept {
    destroy(uiConfirm);
    destroy(uiBack);
    for (auto& voice : blockVoices) destroy(voice);
    destroy(wind);
    destroy(rain);
    destroy(music);
    if (mastering) mastering->DestroyVoice();
    mastering = nullptr;
    if (engine) engine->Release();
    engine = nullptr;
  }

  HRESULT ensureComApartment() noexcept {
    if (comReady) return S_OK;
    const HRESULT result = CoInitializeEx(nullptr, COINIT_MULTITHREADED);
    if (SUCCEEDED(result)) {
      comReady = true;
      ownsComInitialization = true;
      return S_OK;
    }
    if (result == RPC_E_CHANGED_MODE) {
      // The host already owns a single-threaded apartment. COM is still usable;
      // only its apartment model cannot be changed by this component.
      comReady = true;
      return S_OK;
    }
    return result;
  }

  HRESULT createMasteringVoiceWithFallback(HRESULT& enumerationResult,
                                            std::size_t& endpointAttempts) {
    enumerationResult = S_OK;
    endpointAttempts = 0;
    HRESULT result = engine->CreateMasteringVoice(&mastering);
    if (SUCCEEDED(result)) return result;

    const HRESULT defaultResult = result;
    auto endpoints = enumerateActiveAudioEndpoints();
    enumerationResult = endpoints.result;
    for (const auto& endpointId : endpoints.ids) {
      ++endpointAttempts;
      result = engine->CreateMasteringVoice(
        &mastering, XAUDIO2_DEFAULT_CHANNELS, XAUDIO2_DEFAULT_SAMPLERATE, 0,
        endpointId.c_str(), nullptr, AudioCategory_GameEffects);
      if (SUCCEEDED(result)) return result;
    }
    return defaultResult;
  }
#endif
};

AudioEngine::AudioEngine() : impl_(std::make_unique<Impl>()) {}

AudioEngine::~AudioEngine() {
#ifdef _WIN32
  if (!impl_) return;
  impl_->shutdownAudio();
  if (impl_->ownsComInitialization) CoUninitialize();
#endif
}

bool AudioEngine::initialize(std::string& error) {
#ifdef _WIN32
  if (available()) return true;
  error.clear();
  impl_->shutdownAudio();
  const HRESULT comResult = impl_->ensureComApartment();
  if (FAILED(comResult)) {
    error = "COM initialization for XAudio2 failed (" + hresultDescription(comResult) +
            "); continuing without audio";
    return false;
  }

  const HRESULT engineResult = XAudio2Create(&impl_->engine, 0, XAUDIO2_DEFAULT_PROCESSOR);
  if (FAILED(engineResult) || !impl_->engine) {
    error = "XAudio2 initialization failed (" + hresultDescription(engineResult) +
            "); continuing without audio";
    impl_->shutdownAudio();
    return false;
  }

  HRESULT enumerationResult = S_OK;
  std::size_t endpointAttempts = 0;
  const HRESULT masteringResult =
    impl_->createMasteringVoiceWithFallback(enumerationResult, endpointAttempts);
  if (FAILED(masteringResult)) {
    std::ostringstream message;
    message << "XAudio2 mastering voice creation failed ("
            << hresultDescription(masteringResult) << "; tried " << endpointAttempts
            << " active output device" << (endpointAttempts == 1 ? "" : "s");
    if (FAILED(enumerationResult)) {
      message << "; endpoint enumeration: " << hresultDescription(enumerationResult);
    }
    message << "); continuing without audio";
    error = message.str();
    impl_->shutdownAudio();
    return false;
  }

  HRESULT voiceResult = S_OK;
  std::string_view voiceName;
  auto createVoice = [&](Impl::Voice& voice, std::vector<std::int16_t> samples, bool stereo,
                         bool loop, float gain, std::string_view name) {
    if (FAILED(voiceResult)) return;
    voiceResult = impl_->createVoice(voice, std::move(samples), stereo, loop, gain);
    if (FAILED(voiceResult)) voiceName = name;
  };

  try {
    createVoice(impl_->uiConfirm, synthTone(0.11f, 720.0f, 0.08f, 11, false),
                false, false, 0.50f, "UI confirm");
    createVoice(impl_->uiBack, synthTone(0.13f, 430.0f, 0.12f, 13, true),
                false, false, 0.42f, "UI back");
    constexpr std::array<float, 8> tones{
      150.0f, 112.0f, 235.0f, 182.0f, 310.0f, 570.0f, 96.0f, 840.0f};
    constexpr std::array<float, 8> noise{
      0.44f, 0.58f, 0.70f, 0.38f, 0.60f, 0.10f, 0.22f, 0.05f};
    for (std::size_t material = 0; material < 8; ++material) {
      createVoice(impl_->blockVoices[material * 2],
        synthTone(0.15f, tones[material], noise[material],
                  static_cast<std::uint32_t>(31 + material), false),
        false, false, 0.70f, "block placement");
      createVoice(impl_->blockVoices[material * 2 + 1],
        synthTone(0.20f, tones[material] * 0.78f,
                  std::min(1.0f, noise[material] + 0.14f),
                  static_cast<std::uint32_t>(71 + material), true),
        false, false, 0.74f, "block removal");
    }
    createVoice(impl_->wind, synthWind(5.0f, 101, false), true, true, 0.36f, "wind loop");
    createVoice(impl_->rain, synthWind(3.0f, 211, true), true, true, 0.42f, "rain loop");
    createVoice(impl_->music, synthMusic(12.0f), true, true, 0.34f, "music loop");
  } catch (const std::exception& exception) {
    error = std::string("Procedural audio synthesis failed (") + exception.what() +
            "); continuing without audio";
    impl_->shutdownAudio();
    return false;
  } catch (...) {
    error = "Procedural audio synthesis failed; continuing without audio";
    impl_->shutdownAudio();
    return false;
  }

  if (FAILED(voiceResult)) {
    error = "XAudio2 " + std::string(voiceName) + " voice creation failed (" +
            hresultDescription(voiceResult) + "); continuing without audio";
    impl_->shutdownAudio();
    return false;
  }
  setVolumes(impl_->volumes);
  update(0.0);
  return true;
#else
  error = "Audio is available in the Windows build only";
  return false;
#endif
}

bool AudioEngine::available() const noexcept {
#ifdef _WIN32
  return impl_ && impl_->engine && impl_->mastering;
#else
  return false;
#endif
}

void AudioEngine::setVolumes(VolumeSettings settings) noexcept {
  impl_->volumes = sanitized(settings);
#ifdef _WIN32
  if (impl_->mastering) impl_->mastering->SetVolume(impl_->volumes.master);
#endif
}

const VolumeSettings& AudioEngine::volumes() const noexcept { return impl_->volumes; }

void AudioEngine::setPaused(bool paused) noexcept { impl_->paused = paused; }

void AudioEngine::setWeather(float precipitation, float wind) noexcept {
  impl_->rainTarget = clampVolume(precipitation);
  impl_->windTarget = clampVolume(wind);
}

void AudioEngine::update(double deltaSeconds) noexcept {
  const float dt = static_cast<float>(std::clamp(deltaSeconds, 0.0, 0.1));
  const float rainBlend = 1.0f - std::exp(-dt / 0.8f);
  const float windBlend = 1.0f - std::exp(-dt / 1.8f);
  impl_->rainLevel += (impl_->rainTarget - impl_->rainLevel) * rainBlend;
  impl_->windLevel += (impl_->windTarget - impl_->windLevel) * windBlend;
#ifdef _WIN32
  if (!available()) return;
  const float pauseGain = impl_->paused ? 0.35f : 1.0f;
  if (impl_->wind.source) impl_->wind.source->SetVolume(impl_->wind.gain * impl_->volumes.ambient *
    (0.18f + impl_->windLevel * 0.82f) * pauseGain);
  if (impl_->rain.source) impl_->rain.source->SetVolume(impl_->rain.gain * impl_->volumes.ambient *
    impl_->rainLevel * pauseGain);
  if (impl_->music.source) impl_->music.source->SetVolume(impl_->music.gain * impl_->volumes.music *
    (impl_->paused ? 0.58f : 1.0f));
#endif
}

void AudioEngine::playUi(bool confirm) noexcept {
#ifdef _WIN32
  if (!available()) return;
  Impl::replay(confirm ? impl_->uiConfirm : impl_->uiBack, impl_->volumes.ui);
#else
  (void)confirm;
#endif
}

void AudioEngine::playBlock(BlockSound material, bool placed) noexcept {
#ifdef _WIN32
  if (!available()) return;
  const std::size_t index = std::min<std::size_t>(static_cast<std::size_t>(material), 7) * 2 + (placed ? 0 : 1);
  Impl::replay(impl_->blockVoices[index], impl_->volumes.effects);
#else
  (void)material;
  (void)placed;
#endif
}

} // namespace koa::audio
