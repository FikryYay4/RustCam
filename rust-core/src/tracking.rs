//! State machine autofocus tracking.
//! Deteksi wajah/mata/objek datang dari ML Kit di sisi Android,
//! modul ini yang memutuskan region AF/AE tiap frame: prioritas
//! mata > wajah > objek sentuhan, gerakan dihaluskan, subjek
//! ditahan saat deteksi hilang sesaat. Logika murni, tanpa ML.

/// Kotak ternormalisasi 0..1 terhadap frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BBox {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl BBox {
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetectionKind {
    Eye,
    Face,
    Object,
}

impl DetectionKind {
    fn priority(&self) -> u8 {
        match self {
            DetectionKind::Eye => 3,
            DetectionKind::Face => 2,
            DetectionKind::Object => 1,
        }
    }
}

/// Satu deteksi dari ML Kit / detektor objek.
#[derive(Debug, Clone, Copy)]
pub struct Detection {
    pub kind: DetectionKind,
    pub bbox: BBox,
    pub confidence: f32,
}

/// Keluaran per frame untuk diterapkan sebagai region AF/AE Camera2.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackOutput {
    pub region: BBox,
    /// True kalau subjek terkunci (deteksi aktif atau masih ditahan).
    pub locked: bool,
    pub source: Option<DetectionKind>,
    /// Berapa frame deteksi sudah hilang, 0 kalau sedang terlihat.
    pub lost_frames: u32,
}

struct TrackState {
    center: (f32, f32),
    size: (f32, f32),
    velocity: (f32, f32), // per detik, untuk prediksi saat hilang
    kind: DetectionKind,
    lost_frames: u32,
}

pub struct AfTracker {
    /// Faktor smoothing EMA 0..1, besar berarti lebih responsif.
    alpha: f32,
    /// Frame maksimum subjek ditahan saat deteksi hilang.
    max_lost_frames: u32,
    /// Ukuran region minimum supaya AF tidak terlalu sempit.
    min_region: f32,
    state: Option<TrackState>,
    /// Titik sentuh pengguna yang mengunci subjek, kalau ada.
    touch_lock: Option<(f32, f32)>,
}

impl Default for AfTracker {
    fn default() -> Self {
        Self::new(0.45, 15)
    }
}

impl AfTracker {
    pub fn new(alpha: f32, max_lost_frames: u32) -> Self {
        Self {
            alpha: alpha.clamp(0.05, 1.0),
            max_lost_frames,
            min_region: 0.08,
            state: None,
            touch_lock: None,
        }
    }

    /// Pengguna menyentuh layar: kunci subjek di titik itu.
    pub fn touch(&mut self, x: f32, y: f32) {
        self.touch_lock = Some((x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)));
        // Sentuhan baru berarti target baru, buang kunci lama.
        self.state = None;
    }

    pub fn clear_lock(&mut self) {
        self.touch_lock = None;
        self.state = None;
    }

    // Pilih deteksi terbaik: yang disentuh pengguna menang,
    // selain itu prioritas mata > wajah > objek, lalu confidence.
    fn pick<'a>(&self, detections: &'a [Detection]) -> Option<&'a Detection> {
        let usable: Vec<&Detection> = detections.iter().filter(|d| d.confidence >= 0.4).collect();
        if usable.is_empty() {
            return None;
        }
        if let Some((tx, ty)) = self.touch_lock {
            if let Some(d) = usable.iter().find(|d| d.bbox.contains(tx, ty)) {
                return Some(d);
            }
            // Tidak ada yang memuat titik sentuh: ambil yang terdekat
            // asal masih masuk akal jaraknya.
            let nearest = usable.iter().min_by(|a, b| {
                let da = dist2(a.bbox.center(), (tx, ty));
                let db = dist2(b.bbox.center(), (tx, ty));
                da.partial_cmp(&db).unwrap()
            })?;
            if dist2(nearest.bbox.center(), (tx, ty)) < 0.09 {
                return Some(nearest);
            }
            return None;
        }
        usable.into_iter().max_by(|a, b| {
            a.kind
                .priority()
                .cmp(&b.kind.priority())
                .then(a.confidence.partial_cmp(&b.confidence).unwrap())
        })
    }

    /// Proses satu frame. dt detik sejak frame sebelumnya.
    pub fn update(&mut self, detections: &[Detection], dt: f32) -> Option<TrackOutput> {
        let dt = dt.clamp(0.001, 0.25);
        match self.pick(detections) {
            Some(det) => {
                let target_center = det.bbox.center();
                let target_size = (det.bbox.w, det.bbox.h);
                match &mut self.state {
                    Some(st) => {
                        // Kecepatan dari perpindahan sebelum smoothing.
                        let vel = (
                            (target_center.0 - st.center.0) / dt,
                            (target_center.1 - st.center.1) / dt,
                        );
                        st.velocity = (
                            st.velocity.0 + self.alpha * (vel.0 - st.velocity.0),
                            st.velocity.1 + self.alpha * (vel.1 - st.velocity.1),
                        );
                        st.center = (
                            st.center.0 + self.alpha * (target_center.0 - st.center.0),
                            st.center.1 + self.alpha * (target_center.1 - st.center.1),
                        );
                        st.size = (
                            st.size.0 + self.alpha * (target_size.0 - st.size.0),
                            st.size.1 + self.alpha * (target_size.1 - st.size.1),
                        );
                        st.kind = det.kind;
                        st.lost_frames = 0;
                    }
                    None => {
                        self.state = Some(TrackState {
                            center: target_center,
                            size: target_size,
                            velocity: (0.0, 0.0),
                            kind: det.kind,
                            lost_frames: 0,
                        });
                    }
                }
                Some(self.output(true))
            }
            None => {
                // Tidak ada deteksi: kalau pengguna baru menyentuh,
                // region di titik sentuh supaya AF tetap bekerja.
                if self.state.is_none() {
                    if let Some((tx, ty)) = self.touch_lock {
                        return Some(TrackOutput {
                            region: self
                                .region_around((tx, ty), (self.min_region, self.min_region)),
                            locked: false,
                            source: None,
                            lost_frames: 0,
                        });
                    }
                    return None;
                }
                let st = self.state.as_mut().unwrap();
                st.lost_frames += 1;
                if st.lost_frames > self.max_lost_frames {
                    self.state = None;
                    self.touch_lock = None;
                    return None;
                }
                // Prediksi gerak selama hilang sesaat.
                st.center.0 = (st.center.0 + st.velocity.0 * dt).clamp(0.0, 1.0);
                st.center.1 = (st.center.1 + st.velocity.1 * dt).clamp(0.0, 1.0);
                Some(self.output(true))
            }
        }
    }

    fn region_around(&self, center: (f32, f32), size: (f32, f32)) -> BBox {
        let w = size.0.max(self.min_region).min(1.0);
        let h = size.1.max(self.min_region).min(1.0);
        BBox {
            x: (center.0 - w / 2.0).clamp(0.0, 1.0 - w),
            y: (center.1 - h / 2.0).clamp(0.0, 1.0 - h),
            w,
            h,
        }
    }

    fn output(&self, locked: bool) -> TrackOutput {
        let st = self.state.as_ref().unwrap();
        TrackOutput {
            region: self.region_around(st.center, st.size),
            locked,
            source: Some(st.kind),
            lost_frames: st.lost_frames,
        }
    }
}

fn dist2(a: (f32, f32), b: (f32, f32)) -> f32 {
    let dx = a.0 - b.0;
    let dy = a.1 - b.1;
    dx * dx + dy * dy
}

#[cfg(test)]
mod tests {
    use super::*;

    fn det(kind: DetectionKind, x: f32, y: f32) -> Detection {
        Detection {
            kind,
            bbox: BBox {
                x,
                y,
                w: 0.2,
                h: 0.2,
            },
            confidence: 0.9,
        }
    }

    #[test]
    fn prioritas_mata_di_atas_wajah() {
        let mut t = AfTracker::default();
        let out = t
            .update(
                &[
                    det(DetectionKind::Face, 0.4, 0.4),
                    det(DetectionKind::Eye, 0.45, 0.42),
                ],
                1.0 / 30.0,
            )
            .unwrap();
        assert_eq!(out.source, Some(DetectionKind::Eye));
        assert!(out.locked);
    }

    #[test]
    fn gerakan_dihaluskan_tidak_melompat() {
        let mut t = AfTracker::default();
        let first = t
            .update(&[det(DetectionKind::Face, 0.1, 0.4)], 1.0 / 30.0)
            .unwrap();
        let second = t
            .update(&[det(DetectionKind::Face, 0.7, 0.4)], 1.0 / 30.0)
            .unwrap();
        // Region bergerak ke arah target tapi tidak langsung sampai.
        assert!(second.region.x > first.region.x);
        assert!(second.region.center().0 < 0.8);
    }

    #[test]
    fn hilang_sesaat_ditahan_lalu_dilepas() {
        let mut t = AfTracker::new(0.5, 3);
        t.update(&[det(DetectionKind::Face, 0.4, 0.4)], 1.0 / 30.0);
        for i in 1..=3 {
            let out = t.update(&[], 1.0 / 30.0).unwrap();
            assert!(out.locked);
            assert_eq!(out.lost_frames, i);
        }
        assert!(t.update(&[], 1.0 / 30.0).is_none());
    }

    #[test]
    fn prediksi_mengikuti_arah_gerak_saat_hilang() {
        let mut t = AfTracker::new(1.0, 15);
        t.update(&[det(DetectionKind::Object, 0.2, 0.4)], 1.0 / 30.0);
        t.update(&[det(DetectionKind::Object, 0.3, 0.4)], 1.0 / 30.0);
        let before = t
            .update(&[det(DetectionKind::Object, 0.4, 0.4)], 1.0 / 30.0)
            .unwrap();
        let lost = t.update(&[], 1.0 / 30.0).unwrap();
        assert!(lost.region.center().0 > before.region.center().0);
    }

    #[test]
    fn sentuhan_mengunci_objek_yang_disentuh() {
        let mut t = AfTracker::default();
        t.touch(0.15, 0.5);
        let out = t
            .update(
                &[
                    det(DetectionKind::Face, 0.7, 0.4),
                    det(DetectionKind::Object, 0.05, 0.4),
                ],
                1.0 / 30.0,
            )
            .unwrap();
        // Objek yang disentuh menang atas wajah di tempat lain.
        assert_eq!(out.source, Some(DetectionKind::Object));
    }

    #[test]
    fn sentuhan_tanpa_deteksi_tetap_ada_region() {
        let mut t = AfTracker::default();
        t.touch(0.5, 0.5);
        let out = t.update(&[], 1.0 / 30.0).unwrap();
        assert!(!out.locked);
        assert!((out.region.center().0 - 0.5).abs() < 0.01);
    }

    #[test]
    fn tanpa_deteksi_dan_sentuhan_tidak_ada_region() {
        let mut t = AfTracker::default();
        assert!(t.update(&[], 1.0 / 30.0).is_none());
    }

    #[test]
    fn region_selalu_di_dalam_frame_dan_ukuran_minimum() {
        let mut t = AfTracker::default();
        let kecil = Detection {
            kind: DetectionKind::Eye,
            bbox: BBox {
                x: 0.99,
                y: 0.99,
                w: 0.01,
                h: 0.01,
            },
            confidence: 0.95,
        };
        let out = t.update(&[kecil], 1.0 / 30.0).unwrap();
        assert!(out.region.w >= 0.08);
        assert!(out.region.x + out.region.w <= 1.0 + 0.001);
        assert!(out.region.y + out.region.h <= 1.0 + 0.001);
    }

    #[test]
    fn confidence_rendah_diabaikan() {
        let mut t = AfTracker::default();
        let mut d = det(DetectionKind::Face, 0.4, 0.4);
        d.confidence = 0.2;
        assert!(t.update(&[d], 1.0 / 30.0).is_none());
    }
}
