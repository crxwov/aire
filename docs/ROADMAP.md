# aire. Roadmap

- [x] **01** Project architecture & 8-crate Cargo workspace
- [x] **02** Design system & Studio UI (`deytt. × Nothing × Apple Pro Apps`)
- [x] **03** Audio capture & playback via CPAL (`rtrb` SPSC rings, VB-CABLE routing)
- [x] **04** Spectrum analyzer (`rustfft` 2048-pt Hann) & IN/OUT meters
- [x] **05** Parametric EQ (32 biquad bands, dynamic EQ, solo, Undo/Redo, A/B)
- [x] **06** Compressor (soft knee, ratio, attack/release, makeup, GR meter)
- [x] **07** Gate & Limiter
- [x] **08** De-esser & basic adaptive Denoise
- [x] **09** Reorderable Signal Chain (drag-and-drop)
- [ ] **10** Voice Mirror (low-latency local monitoring loop with dedicated level)
- [ ] **11** Custom user profiles & preset import/export
- [ ] **12** Background mode & system tray integration
- [ ] **13** Native virtual microphone driver (`aire microphone` — Windows/PipeWire/CoreAudio)
- [ ] **14** RNNoise / DeepFilterNet neural noise suppression
- [ ] **15** Third-party plugin hosting & release optimization
