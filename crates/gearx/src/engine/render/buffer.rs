use std::marker::PhantomData;

use wgpu::util::DeviceExt;

pub struct GpuBuffer<T: bytemuck::Pod> {
    pub buffer: wgpu::Buffer,
    pub size: u64,
    _marker: PhantomData<T>,
}

impl<T: bytemuck::Pod> GpuBuffer<T> {
    pub fn new(
        device: &wgpu::Device,
        label: &str,
        usage: wgpu::BufferUsages,
        contents: &[T],
    ) -> Self {
        let bytes = bytemuck::cast_slice(contents);
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: bytes,
            usage,
        });
        Self {
            size: bytes.len() as u64,
            buffer,
            _marker: PhantomData,
        }
    }

    pub fn update(&self, queue: &wgpu::Queue, contents: &[T]) {
        queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(contents));
    }

    pub fn as_entire_buffer_binding(&self) -> wgpu::BindingResource<'_> {
        wgpu::BindingResource::Buffer(self.buffer.as_entire_buffer_binding())
    }
}

pub struct UniformBuffer<T: bytemuck::Pod> {
    buffer: wgpu::Buffer,
    _size: u64,
    _marker: PhantomData<T>,
}

impl<T: bytemuck::Pod> UniformBuffer<T> {
    pub fn new(device: &wgpu::Device, label: &str, data: &T) -> Self {
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: bytemuck::bytes_of(data),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        Self {
            _size: std::mem::size_of::<T>() as u64,
            buffer,
            _marker: PhantomData,
        }
    }

    pub fn update(&self, queue: &wgpu::Queue, data: &T) {
        queue.write_buffer(&self.buffer, 0, bytemuck::bytes_of(data));
    }

    pub fn binding(&self) -> wgpu::BindingResource<'_> {
        wgpu::BindingResource::Buffer(self.buffer.as_entire_buffer_binding())
    }

    pub fn raw_buffer(&self) -> &wgpu::Buffer {
        &self.buffer
    }
}

pub struct VertexBuffer<T: bytemuck::Pod> {
    buffer: wgpu::Buffer,
    num_vertices: u32,
    _marker: PhantomData<T>,
}

impl<T: bytemuck::Pod> VertexBuffer<T> {
    pub fn new(device: &wgpu::Device, label: &str, vertices: &[T]) -> Self {
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: bytemuck::cast_slice(vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        Self {
            num_vertices: vertices.len() as u32,
            buffer,
            _marker: PhantomData,
        }
    }

    pub fn slice(&self) -> wgpu::BufferSlice<'_> {
        self.buffer.slice(..)
    }

    pub fn num_vertices(&self) -> u32 {
        self.num_vertices
    }

    pub fn raw_buffer(&self) -> &wgpu::Buffer {
        &self.buffer
    }
}

pub struct IndexBuffer {
    buffer: wgpu::Buffer,
    num_indices: u32,
}

impl IndexBuffer {
    pub fn new(device: &wgpu::Device, label: &str, indices: &[u32]) -> Self {
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: bytemuck::cast_slice(indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        Self {
            num_indices: indices.len() as u32,
            buffer,
        }
    }

    pub fn slice(&self) -> wgpu::BufferSlice<'_> {
        self.buffer.slice(..)
    }

    pub fn num_indices(&self) -> u32 {
        self.num_indices
    }

    pub fn raw_buffer(&self) -> &wgpu::Buffer {
        &self.buffer
    }
}
