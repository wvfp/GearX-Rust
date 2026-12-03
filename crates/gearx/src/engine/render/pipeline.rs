use anyhow::Result;
use tracing::info;

pub struct PipelineBuilder<'a> {
    device: &'a wgpu::Device,
    format: wgpu::TextureFormat,
    shader_module: Option<wgpu::ShaderModule>,
    vertex_layouts: Vec<wgpu::VertexBufferLayout<'a>>,
    bind_group_layouts: Vec<wgpu::BindGroupLayout>,
    depth_format: Option<wgpu::TextureFormat>,
    label: Option<&'a str>,
}

impl<'a> PipelineBuilder<'a> {
    pub fn new(device: &'a wgpu::Device, format: wgpu::TextureFormat) -> Self {
        Self {
            device,
            format,
            shader_module: None,
            vertex_layouts: Vec::new(),
            bind_group_layouts: Vec::new(),
            depth_format: None,
            label: None,
        }
    }

    pub fn with_label(mut self, label: &'a str) -> Self {
        self.label = Some(label);
        self
    }

    pub fn with_shader(mut self, source: &str) -> Result<Self> {
        let module = self
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: self.label.or(Some("shader")),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
        self.shader_module = Some(module);
        Ok(self)
    }

    pub fn with_vertex_layout<T: bytemuck::Pod>(
        mut self,
        attributes: &'a [wgpu::VertexAttribute],
    ) -> Self {
        let layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<T>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes,
        };
        self.vertex_layouts.push(layout);
        self
    }

    pub fn with_bind_group_layout(mut self, layout: wgpu::BindGroupLayout) -> Self {
        self.bind_group_layouts.push(layout);
        self
    }

    pub fn with_depth(mut self, format: wgpu::TextureFormat) -> Self {
        self.depth_format = Some(format);
        self
    }

    pub fn build(self) -> Result<wgpu::RenderPipeline> {
        let shader_module = self
            .shader_module
            .ok_or_else(|| anyhow::anyhow!("Shader module not set. Call with_shader() first"))?;

        // In wgpu 29, bind_group_layouts is &[Option<&BindGroupLayout>]
        let bgl_refs: Vec<Option<&wgpu::BindGroupLayout>> =
            self.bind_group_layouts.iter().map(Some).collect();

        let pipeline_layout = self
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: self.label,
                bind_group_layouts: &bgl_refs,
                immediate_size: 0,
            });

        let pipeline = self
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: self.label,
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader_module,
                    entry_point: Some("vs_main"),
                    buffers: &self.vertex_layouts,
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader_module,
                    entry_point: Some("fs_main"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: self.format,
                        blend: Some(wgpu::BlendState::REPLACE),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    strip_index_format: None,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: Some(wgpu::Face::Back),
                    polygon_mode: wgpu::PolygonMode::Fill,
                    unclipped_depth: false,
                    conservative: false,
                },
                depth_stencil: self.depth_format.map(|format| wgpu::DepthStencilState {
                    format,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: 1,
                    mask: !0,
                    alpha_to_coverage_enabled: false,
                },
                multiview_mask: None,
                cache: None,
            });

        info!(target: "gearx::render", "Graphics pipeline created");
        Ok(pipeline)
    }
}

pub struct BindGroupBuilder<'a> {
    device: &'a wgpu::Device,
    layout: &'a wgpu::BindGroupLayout,
    entries: Vec<wgpu::BindGroupEntry<'a>>,
    label: Option<&'a str>,
}

impl<'a> BindGroupBuilder<'a> {
    pub fn new(device: &'a wgpu::Device, layout: &'a wgpu::BindGroupLayout) -> Self {
        Self {
            device,
            layout,
            entries: Vec::new(),
            label: None,
        }
    }

    pub fn with_label(mut self, label: &'a str) -> Self {
        self.label = Some(label);
        self
    }

    pub fn with_uniform(mut self, buffer: &'a wgpu::Buffer, binding: u32) -> Self {
        self.entries.push(wgpu::BindGroupEntry {
            binding,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer,
                offset: 0,
                size: None,
            }),
        });
        self
    }

    pub fn with_texture_sampler(
        mut self,
        view: &'a wgpu::TextureView,
        sampler: &'a wgpu::Sampler,
        binding: u32,
    ) -> Self {
        self.entries.push(wgpu::BindGroupEntry {
            binding,
            resource: wgpu::BindingResource::TextureView(view),
        });
        self.entries.push(wgpu::BindGroupEntry {
            binding: binding + 1,
            resource: wgpu::BindingResource::Sampler(sampler),
        });
        self
    }

    pub fn build(self) -> wgpu::BindGroup {
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: self.label,
            layout: self.layout,
            entries: &self.entries,
        })
    }
}

pub fn create_bind_group_layout(
    device: &wgpu::Device,
    entries: &[wgpu::BindGroupLayoutEntry],
) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("bind_group_layout"),
        entries,
    })
}
