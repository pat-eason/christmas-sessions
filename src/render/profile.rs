//! GPU time per pass, for `--shot … --profile`.

use std::cell::RefCell;
use wgpu::BufferUsages as Bu;

const MAX: u32 = 128;

pub struct Profiler {
    set: wgpu::QuerySet,
    resolved: wgpu::Buffer,
    readback: wgpu::Buffer,
    period: f32,
    names: RefCell<Vec<&'static str>>,
    last: RefCell<Vec<&'static str>>,
}

impl Profiler {
    pub fn new(dev: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let size = MAX as u64 * 8;
        let buf = |usage| dev.create_buffer(&wgpu::BufferDescriptor { label: Some("timings"), size, usage, mapped_at_creation: false });
        Self {
            set: dev.create_query_set(&wgpu::QuerySetDescriptor { label: None, ty: wgpu::QueryType::Timestamp, count: MAX }),
            resolved: buf(Bu::QUERY_RESOLVE | Bu::COPY_SRC),
            readback: buf(Bu::COPY_DST | Bu::MAP_READ),
            period: queue.get_timestamp_period(),
            names: RefCell::default(),
            last: RefCell::default(),
        }
    }
    fn next(&self, name: &'static str) -> (Option<u32>, Option<u32>) {
        let mut n = self.names.borrow_mut();
        n.push(name);
        let i = (n.len() as u32 - 1) * 2;
        (Some(i), Some(i + 1))
    }
    pub fn compute(&self, name: &'static str) -> wgpu::ComputePassTimestampWrites<'_> {
        let (b, e) = self.next(name);
        wgpu::ComputePassTimestampWrites { query_set: &self.set, beginning_of_pass_write_index: b, end_of_pass_write_index: e }
    }
    pub fn render(&self, name: &'static str) -> wgpu::RenderPassTimestampWrites<'_> {
        let (b, e) = self.next(name);
        wgpu::RenderPassTimestampWrites { query_set: &self.set, beginning_of_pass_write_index: b, end_of_pass_write_index: e }
    }
    pub fn resolve(&self, enc: &mut wgpu::CommandEncoder) {
        let n = self.names.borrow().len() as u32 * 2;
        enc.resolve_query_set(&self.set, 0..n, &self.resolved, 0);
        enc.copy_buffer_to_buffer(&self.resolved, 0, &self.readback, 0, n as u64 * 8);
        *self.last.borrow_mut() = std::mem::take(&mut *self.names.borrow_mut());
    }
    /// Milliseconds per pass in the last frame, same-named passes summed.
    pub fn read(&self, dev: &wgpu::Device) -> Vec<(&'static str, f64)> {
        let slice = self.readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        if dev.poll(wgpu::PollType::wait_indefinitely()).is_err() {
            return vec![];
        }
        let Ok(data) = slice.get_mapped_range() else { return vec![] };
        let t: Vec<u64> = data.chunks_exact(8).map(|c| u64::from_le_bytes(c.try_into().expect("eight bytes"))).collect();
        let mut out: Vec<(&'static str, f64)> = vec![];
        for (i, name) in self.last.borrow().iter().enumerate() {
            let ms = t[i * 2 + 1].saturating_sub(t[i * 2]) as f64 * self.period as f64 * 1e-6;
            match out.iter_mut().find(|o| o.0 == *name) {
                Some(o) => o.1 += ms,
                None => out.push((name, ms)),
            }
        }
        out
    }
}
