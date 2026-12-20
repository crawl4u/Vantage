use bevy::prelude::Component;
/// Presentation-only exposure; removing this component releases the per-view blur resources.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct CameraMotionBlur {
    pub exposure_seconds: f32,
    pub samples: u32,
    pub reset_epoch: u64,
    pub delta_seconds: f32,
}

/// Motion blur as a short average over what was on screen, hand and held item included: how a video shot at a high
/// frame rate and averaged down to a lower one looks.
///
/// A view without this component keeps no history; removing it releases the history textures.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct FrameBlend {
    /// How long a span of recent frames each picture averages, in seconds: the shutter's open time.
    pub exposure_seconds: f32,
    /// Seconds since the previous frame, so the average spans the same time whatever the frame rate.
    pub delta_seconds: f32,
    /// Changes when the picture jumps (teleport, new world), which starts the history afresh.
    pub reset_epoch: u64,
}
