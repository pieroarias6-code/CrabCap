use super::*;

pub(super) struct Pixels {
    pub width: u32,
    pub height: u32,
    data: Vec<u8>,
    texture: Option<ID3D11Texture2D>,
}

impl Pixels {
    pub fn recycle(self, shared: &Shared) {
        if !self.data.is_empty() {
            *shared.spare.lock().unwrap() = self.data;
        }
    }
    pub fn device(&self) -> Option<ID3D11Device> {
        unsafe { self.texture.as_ref()?.GetDevice().ok() }
    }
    pub fn download(&mut self) -> WinResult<()> {
        if let Some(texture) = &self.texture {
            let buffer = surface(texture)?;
            self.data
                .resize(self.width as usize * self.height as usize * 4, 0);
            unsafe {
                buffer
                    .cast::<IMF2DBuffer>()?
                    .ContiguousCopyTo(&mut self.data)?;
            }
            self.texture = None;
        }
        Ok(())
    }
    pub fn video_sample(&self, t: i64, dt: i64) -> WinResult<IMFSample> {
        unsafe {
            if let Some(texture) = &self.texture {
                let buffer = surface(texture)?;
                let result = MFCreateSample()?;
                result.AddBuffer(&buffer)?;
                result.SetSampleTime(t)?;
                result.SetSampleDuration(dt)?;
                Ok(result)
            } else {
                sample(&self.data, t, dt)
            }
        }
    }
}
fn surface(texture: &ID3D11Texture2D) -> WinResult<IMFMediaBuffer> {
    unsafe {
        let buffer = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, texture, 0, false)?;
        let size = buffer.cast::<IMF2DBuffer>()?.GetContiguousLength()?;
        buffer.SetCurrentLength(size)?;
        Ok(buffer)
    }
}

// The capture pool can reuse its texture as soon as the callback returns.
// Own a separate GPU surface until the asynchronous encoder releases it.
pub(super) fn texture(frame: &Frame, width: u32, height: u32) -> WinResult<Pixels> {
    unsafe {
        let mut desc = *frame.desc();
        desc.Width = width;
        desc.Height = height;
        desc.Usage = D3D11_USAGE_DEFAULT;
        desc.CPUAccessFlags = 0;
        desc.MiscFlags = 0;
        desc.BindFlags = D3D11_BIND_SHADER_RESOURCE.0 as u32 | D3D11_BIND_RENDER_TARGET.0 as u32;
        let mut texture = None;
        frame
            .device()
            .CreateTexture2D(&desc, None, Some(&mut texture))?;
        let texture = texture.ok_or_else(null_result)?;
        let region = D3D11_BOX {
            left: 0,
            top: 0,
            front: 0,
            right: width,
            bottom: height,
            back: 1,
        };
        frame.device_context().CopySubresourceRegion(
            &texture,
            0,
            0,
            0,
            0,
            frame.as_raw_texture(),
            0,
            Some(&region),
        );
        Ok(Pixels {
            width,
            height,
            data: Vec::new(),
            texture: Some(texture),
        })
    }
}
pub(super) fn readback(
    frame: &mut Frame,
    shared: &Shared,
    text_filter: &mut text_edges::Filter,
) -> Result<Pixels, Box<dyn std::error::Error + Send + Sync>> {
    let mut buffer = frame.buffer()?;
    let width = buffer.width() & !1;
    let height = buffer.height() & !1;
    let pitch = buffer.row_pitch() as usize;
    let raw = buffer.as_raw_buffer();
    let mut data = std::mem::take(&mut *shared.spare.lock().unwrap());
    let row = width as usize * 4;
    data.resize(row * height as usize, 0);
    if pitch < row || raw.len() < pitch * (height as usize - 1) + row {
        return Err("La textura de Windows está incompleta".into());
    }
    if pitch == row {
        let len = data.len();
        data.copy_from_slice(&raw[..len]);
    } else {
        for (dst, src) in data.chunks_exact_mut(row).zip(raw.chunks(pitch)) {
            dst.copy_from_slice(&src[..row]);
        }
    }
    if shared.text_edges {
        text_filter.apply(&mut data, row);
    }
    Ok(Pixels {
        data,
        width,
        height,
        texture: None,
    })
}
impl Pixels {
    // Preserve the original MP4 geometry and aspect ratio on a resize.
    pub fn fit(&mut self, w: u32, h: u32, work: &mut Vec<u8>) -> WinResult<()> {
        if (w, h) == (self.width, self.height) {
            return Ok(());
        }
        self.download()?;
        let scale = (w as f64 / self.width as f64).min(h as f64 / self.height as f64);
        let dw = ((self.width as f64 * scale).round() as usize).clamp(1, w as usize);
        let dh = ((self.height as f64 * scale).round() as usize).clamp(1, h as usize);
        let left = (w as usize - dw) / 2;
        let top = (h as usize - dh) / 2;
        work.resize(w as usize * h as usize * 4, 0);
        work.fill(0);
        let sw = self.width as usize;
        let step = ((sw as u64) << 32) / dw as u64;
        for y in 0..dh {
            let sy = y * self.height as usize / dh;
            let source = &self.data[sy * sw * 4..(sy + 1) * sw * 4];
            let start = ((top + y) * w as usize + left) * 4;
            let mut x = 0u64;
            for pixel in work[start..start + dw * 4].as_chunks_mut::<4>().0 {
                let j = ((x >> 32) as usize) * 4;
                pixel.copy_from_slice(&source[j..j + 4]);
                x += step;
            }
        }
        self.width = w;
        self.height = h;
        std::mem::swap(work, &mut self.data);
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resize_preserves_aspect_and_clears_bars() {
        let mut p = Pixels {
            width: 4,
            height: 2,
            data: vec![150; 32],
            texture: None,
        };
        p.fit(4, 4, &mut vec![99; 64]).unwrap();
        assert_eq!(&p.data[..16], &[0; 16]);
        assert_eq!(&p.data[16..48], &[150; 32]);
        assert_eq!(&p.data[48..], &[0; 16]);
    }
}
