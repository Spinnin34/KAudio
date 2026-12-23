use kaudio::{config::Config, dsp::amp, master::StereoMaster};

fn tone(rate: u32, seconds: usize, frequency: f64, level: f32) -> Vec<f32> {
    (0..rate as usize * seconds)
        .flat_map(|i| {
            let angle = i as f64 * std::f64::consts::TAU * frequency / rate as f64;
            let left = level * angle.sin() as f32;
            [left, -left]
        })
        .collect()
}

#[test]
fn quiet_audio_keeps_its_samples_and_stereo_image_after_lookahead() {
    for rate in [44100, 48000] {
        let input = tone(rate, 4, 997.0, amp(-36.0));
        let mut output = input.clone();
        let delay = 2 * StereoMaster::lookahead_frames(rate);
        output.resize(input.len() + delay, 0.0);
        let mut master = StereoMaster::new(rate, 1.0, amp(-1.0), Some(-23.0)).unwrap();
        for packet in output.chunks_mut(318) {
            master.process(packet, false).unwrap();
        }
        assert!(output[..delay].iter().all(|&v| v == 0.0));
        assert_eq!(&output[delay..], input);
        let (pre, post) = master.meters();
        assert!((pre.short_term.unwrap() + 36.0).abs() < 0.2);
        assert!((post.momentary.unwrap() + 36.0).abs() < 0.3);
    }
}

#[test]
fn intersample_peak_is_limited_with_and_without_loudness_control() {
    for rate in [44100, 48000] {
        for bypass in [false, true] {
            let mut master = StereoMaster::new(rate, amp(12.0), amp(-3.0), None).unwrap();
            let mut samples: Vec<f32> = (0..rate)
                .flat_map(|i| {
                    let sample = if i % 4 < 2 { 0.78 } else { -0.78 };
                    [sample, -sample]
                })
                .collect();
            samples.extend(vec![0.0; 4096]);
            for packet in samples.chunks_mut(386) {
                master.process(packet, bypass).unwrap();
            }
            let (pre, post) = master.meters();
            assert!(pre.true_peak.unwrap() > -0.4);
            assert!(post.true_peak.unwrap() <= -3.0, "{:?}", post.true_peak);
            assert!(post.true_peak.unwrap() > -4.0);
        }
    }
}

#[test]
fn loud_passages_can_be_reduced_by_more_than_ten_db_independently_of_packet_size() {
    let rate = 48000;
    let input = tone(rate, 11, 997.0, 0.6);
    let mut previous = None;
    for size in [256, 1598] {
        let mut output = input.clone();
        let mut master = StereoMaster::new(rate, 1.0, amp(-1.0), Some(-25.0)).unwrap();
        for packet in output.chunks_mut(size) {
            master.process(packet, false).unwrap();
        }
        let (pre, post) = master.meters();
        assert!(post.short_term.unwrap() < pre.short_term.unwrap() - 17.0);
        assert!((post.short_term.unwrap() + 25.0).abs() < 0.6);
        if let Some(old) = previous {
            assert!(output == old);
        }
        previous = Some(output);
    }
}

#[test]
fn switching_headphones_restores_their_own_tuning() {
    let mut config = Config::default();
    config.select_output("A".into());
    config.master_target_lufs = Some(-31.0);
    config.boost_ceiling_db = -6.0;
    config.select_output("B".into());
    config.master_target_lufs = Some(-19.0);
    config.boost_ceiling_db = -2.0;
    config.select_output("A".into());
    assert_eq!(config.master_target_lufs, Some(-31.0));
    assert_eq!(config.boost_ceiling_db, -6.0);
}
