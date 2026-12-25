use super::canvas::{current_size, object_id, owner_value, recorded_shader_pixels, rejected, resolved};
use super::util::*;
use super::webgl::{FeatureSet, LimitSource, feature_names, recorded_gpu};
use crate::bindings::{v8_str, Kind, Throw};
use crate::dom::ObjId;
use crate::h;
use crate::host::{self, Backing};
use crate::impls::Entry;
use sha2::{Digest, Sha256};

struct Labelled;

struct Shader {
  code: String,
}

struct Pipeline {
  code: String,
}

struct Texture {
  width: u32,
  height: u32,
  layers: u32,
  mips: u32,
  samples: u32,
  dimension: String,
  format: String,
  usage: u32,
  drawn: Option<String>,
}

struct View {
  texture: ObjId,
}

struct Pass {
  texture: Option<ObjId>,
  pipeline: Option<String>,
  drawn: bool,
  encoder: ObjId,
}

#[derive(Clone)]
enum Command {
  Draw { texture: ObjId, code: String },
  Copy { texture: ObjId, buffer: ObjId, bytes_per_row: u32, width: u32, height: u32 },
}

#[derive(Default)]
struct Commands(Vec<Command>);

struct Buffer {
  usage: u32,
  state: &'static str,
  data: Vec<u8>,
}

struct CanvasContext {
  canvas: ObjId,
  configuration: Option<v8::Global<v8::Object>>,
}

fn create<'s, T: 'static>(scope: &mut v8::PinScope<'s, '_>, data: T, iface: &str) -> v8::Local<'s, v8::Object> {
  let realm = host::realm_of_context(scope);
  host::wrap_new(scope, Backing::Data(Box::new(data)), realm, iface)
}

fn code_key(code: &str) -> String {
  Sha256::digest(code.as_bytes()).iter().take(16).map(|byte| format!("{byte:02x}")).collect()
}

fn number_member<'s>(scope: &mut v8::PinScope<'s, '_>, value: v8::Local<'s, v8::Value>, name: &str, fallback: u32) -> u32 {
  dict_f64(scope, value, name).map(|number| number as u32).unwrap_or(fallback)
}

fn extent<'s>(scope: &mut v8::PinScope<'s, '_>, value: v8::Local<'s, v8::Value>) -> [u32; 3] {
  let mut size = [1u32; 3];
  if is_iterable(scope, value) {
    for (slot, item) in size.iter_mut().zip(sequence_items(scope, value, "not a sequence").unwrap_or_default()) {
      *slot = item.number_value(scope).unwrap_or(1.0) as u32;
    }
    return size;
  }
  [number_member(scope, value, "width", 1), number_member(scope, value, "height", 1), number_member(scope, value, "depthOrArrayLayers", 1)]
}

pub fn create_device<'s>(scope: &mut v8::PinScope<'s, '_>) -> v8::Local<'s, v8::Object> {
  create(scope, Labelled, "GPUDevice")
}

pub fn create_canvas_context<'s>(scope: &mut v8::PinScope<'s, '_>, canvas: ObjId) -> ObjId {
  let object = create(scope, CanvasContext { canvas, configuration: None }, "GPUCanvasContext");
  host::obj_id(scope, object).unwrap_or(0)
}

h!(device_member(scope, args, rv) {
  let id = host::this_obj(scope, args)?;
  let name = member_name(args);
  let cached = crate::impls::misc::member_cache(scope, id, &name);
  if let Some(value) = cached {
    rv.set(value);
    return Ok(());
  }
  let device = |key: &str| recorded_gpu("device").and_then(|device| device.get(key));
  let value: v8::Local<v8::Value> = match name.as_str() {
    "limits" => create(scope, LimitSource(device("limits")), "GPUSupportedLimits").into(),
    "features" => create(scope, FeatureSet(feature_names(device("features"))), "GPUSupportedFeatures").into(),
    "adapterInfo" => create(scope, LimitSource(recorded_gpu("adapter").and_then(|adapter| adapter.get("info"))), "GPUAdapterInfo").into(),
    "queue" => create(scope, Labelled, "GPUQueue").into(),
    _ => match v8::PromiseResolver::new(scope) {
      Some(resolver) => resolver.get_promise(scope).into(),
      None => return Err(Throw::Pending),
    },
  };
  crate::impls::misc::cache_member(scope, id, &name, value);
  rv.set(value);
  Ok(())
});

h!(create_shader_module(scope, args, rv) {
  host::this_obj(scope, args)?;
  need(args, 1, "createShaderModule", "GPUDevice")?;
  let code = dict_string(scope, args.get(0), "code").unwrap_or_default();
  rv.set(create(scope, Shader { code }, "GPUShaderModule").into());
  Ok(())
});

fn pipeline_code<'s>(scope: &mut v8::PinScope<'s, '_>, descriptor: v8::Local<'s, v8::Value>, stage: &str) -> String {
  dict_value(scope, descriptor, stage)
    .and_then(|stage| dict_value(scope, stage, "module"))
    .and_then(|module| object_id(scope, module))
    .and_then(|module| host::data_ref::<Shader, _>(module, |shader| shader.code.clone()))
    .unwrap_or_default()
}

h!(create_render_pipeline(scope, args, rv) {
  host::this_obj(scope, args)?;
  let code = pipeline_code(scope, args.get(0), "fragment");
  let pipeline = create(scope, Pipeline { code }, "GPURenderPipeline").into();
  let value = if member_name(args).ends_with("Async") { resolved(scope, pipeline) } else { pipeline };
  rv.set(value);
  Ok(())
});

h!(create_compute_pipeline(scope, args, rv) {
  host::this_obj(scope, args)?;
  let code = pipeline_code(scope, args.get(0), "compute");
  let pipeline = create(scope, Pipeline { code }, "GPUComputePipeline").into();
  let value = if member_name(args).ends_with("Async") { resolved(scope, pipeline) } else { pipeline };
  rv.set(value);
  Ok(())
});

h!(create_texture(scope, args, rv) {
  host::this_obj(scope, args)?;
  let descriptor = args.get(0);
  let size = match dict_value(scope, descriptor, "size") {
    Some(size) => extent(scope, size),
    None => return Err(Throw::Type("Failed to execute 'createTexture' on 'GPUDevice': Failed to read the 'size' property from 'GPUTextureDescriptor': Required member is undefined.".into())),
  };
  let texture = Texture {
    width: size[0],
    height: size[1],
    layers: size[2],
    mips: number_member(scope, descriptor, "mipLevelCount", 1),
    samples: number_member(scope, descriptor, "sampleCount", 1),
    dimension: dict_string(scope, descriptor, "dimension").unwrap_or_else(|| "2d".into()),
    format: dict_string(scope, descriptor, "format").unwrap_or_default(),
    usage: number_member(scope, descriptor, "usage", 0),
    drawn: None,
  };
  rv.set(create(scope, texture, "GPUTexture").into());
  Ok(())
});

h!(texture_member(scope, args, rv) {
  let name = member_name(args);
  let (number, text) = host::this_data::<Texture, _>(scope, args, |texture| match name.as_str() {
    "width" => (texture.width, None),
    "height" => (texture.height, None),
    "depthOrArrayLayers" => (texture.layers, None),
    "mipLevelCount" => (texture.mips, None),
    "sampleCount" => (texture.samples, None),
    "usage" => (texture.usage, None),
    "dimension" => (0, Some(texture.dimension.clone())),
    _ => (0, Some(texture.format.clone())),
  })?;
  match text {
    Some(text) => set_str(scope, rv, &text),
    None => {
      rv.set_uint32(number);
      Ok(())
    }
  }
});

h!(create_view(scope, args, rv) {
  let texture = host::this_obj(scope, args)?;
  rv.set(create(scope, View { texture }, "GPUTextureView").into());
  Ok(())
});

h!(create_buffer(scope, args, rv) {
  host::this_obj(scope, args)?;
  let descriptor = args.get(0);
  let size = dict_f64(scope, descriptor, "size").unwrap_or(0.0).max(0.0) as usize;
  let mapped = dict_bool(scope, descriptor, "mappedAtCreation").unwrap_or(false);
  let buffer = Buffer { usage: number_member(scope, descriptor, "usage", 0), state: if mapped { "mapped" } else { "unmapped" }, data: vec![0; size.min(1 << 28)] };
  rv.set(create(scope, buffer, "GPUBuffer").into());
  Ok(())
});

h!(buffer_size(scope, args, rv) {
  rv.set_double(host::this_data::<Buffer, _>(scope, args, |buffer| buffer.data.len() as f64)?);
  Ok(())
});

h!(buffer_usage(scope, args, rv) {
  rv.set_uint32(host::this_data::<Buffer, _>(scope, args, |buffer| buffer.usage)?);
  Ok(())
});

h!(buffer_map_state(scope, args, rv) {
  let state = host::this_data::<Buffer, _>(scope, args, |buffer| buffer.state)?;
  set_str(scope, rv, state)
});

h!(buffer_map_async(scope, args, rv) {
  host::this_data::<Buffer, _>(scope, args, |buffer| buffer.state = "mapped")?;
  let undefined = v8::undefined(scope).into();
  rv.set(resolved(scope, undefined));
  Ok(())
});

h!(buffer_mapped_range(scope, args, rv) {
  let offset = if args.length() > 0 { arg_f64(scope, args, 0)?.max(0.0) as usize } else { 0 };
  let wanted = if args.length() > 1 { Some(arg_f64(scope, args, 1)?.max(0.0) as usize) } else { None };
  let bytes = host::this_data::<Buffer, _>(scope, args, |buffer| {
    (buffer.state == "mapped").then(|| {
      let end = wanted.map(|size| offset + size).unwrap_or(buffer.data.len()).min(buffer.data.len());
      buffer.data[offset.min(end)..end].to_vec()
    })
  })?;
  let bytes = bytes.ok_or_else(|| Throw::Dom("OperationError", "Failed to execute 'getMappedRange' on 'GPUBuffer': GPUBuffer is not mapped".into()))?;
  rv.set(crate::impls::frames::new_array_buffer(scope, &bytes).into());
  Ok(())
});

h!(buffer_unmap(scope, args, rv) {
  host::this_data::<Buffer, _>(scope, args, |buffer| buffer.state = "unmapped")?;
  Ok(())
});

h!(create_command_encoder(scope, args, rv) {
  host::this_obj(scope, args)?;
  rv.set(create(scope, Commands::default(), "GPUCommandEncoder").into());
  Ok(())
});

h!(begin_render_pass(scope, args, rv) {
  let encoder = host::this_obj(scope, args)?;
  let attachments = dict_value(scope, args.get(0), "colorAttachments").and_then(|list| list.to_object(scope));
  let first = attachments.and_then(|list| list.get_index(scope, 0));
  let view = first.and_then(|attachment| dict_value(scope, attachment, "view")).and_then(|view| object_id(scope, view));
  let texture = view.and_then(|view| host::data_ref::<View, _>(view, |view| view.texture));
  rv.set(create(scope, Pass { texture, pipeline: None, drawn: false, encoder }, "GPURenderPassEncoder").into());
  Ok(())
});

h!(begin_compute_pass(scope, args, rv) {
  let encoder = host::this_obj(scope, args)?;
  rv.set(create(scope, Pass { texture: None, pipeline: None, drawn: false, encoder }, "GPUComputePassEncoder").into());
  Ok(())
});

h!(pass_set_pipeline(scope, args, rv) {
  let code = object_id(scope, args.get(0)).and_then(|pipeline| host::data_ref::<Pipeline, _>(pipeline, |pipeline| pipeline.code.clone()));
  host::this_data::<Pass, _>(scope, args, |pass| pass.pipeline = code)?;
  Ok(())
});

h!(pass_draw(scope, args, rv) {
  host::this_data::<Pass, _>(scope, args, |pass| pass.drawn = true)?;
  Ok(())
});

h!(pass_end(scope, args, rv) {
  let (encoder, command) = host::this_data::<Pass, _>(scope, args, |pass| {
    let command = match (&pass.texture, &pass.pipeline) {
      (Some(texture), Some(code)) if pass.drawn => Some(Command::Draw { texture: *texture, code: code.clone() }),
      _ => None,
    };
    (pass.encoder, command)
  })?;
  if let Some(command) = command {
    host::data_mut::<Commands, _>(encoder, |commands| commands.0.push(command));
  }
  Ok(())
});

h!(copy_texture_to_buffer(scope, args, rv) {
  let texture = dict_value(scope, args.get(0), "texture").and_then(|texture| object_id(scope, texture));
  let buffer = dict_value(scope, args.get(1), "buffer").and_then(|buffer| object_id(scope, buffer));
  let bytes_per_row = number_member(scope, args.get(1), "bytesPerRow", 0);
  let [width, height, _] = extent(scope, args.get(2));
  if let (Some(texture), Some(buffer)) = (texture, buffer) {
    host::this_data::<Commands, _>(scope, args, |commands| commands.0.push(Command::Copy { texture, buffer, bytes_per_row, width, height }))?;
  }
  Ok(())
});

h!(encoder_finish(scope, args, rv) {
  let commands = host::this_data::<Commands, _>(scope, args, |commands| std::mem::take(&mut commands.0))?;
  rv.set(create(scope, Commands(commands), "GPUCommandBuffer").into());
  Ok(())
});

fn execute(command: Command) {
  match command {
    Command::Draw { texture, code } => {
      host::data_mut::<Texture, _>(texture, |texture| texture.drawn = Some(code));
    }
    Command::Copy { texture, buffer, bytes_per_row, width, height } => {
      let Some(Some(code)) = host::data_ref::<Texture, _>(texture, |texture| texture.drawn.clone()) else { return };
      let key = format!("gpu:{}|{width},{height},{bytes_per_row}", code_key(&code));
      if std::env::var("CF_RECORD_KEYS").is_ok() {
        eprintln!("record gpu {key}");
      }
      let Some(pixels) = recorded_shader_pixels(&key) else { return };
      host::data_mut::<Buffer, _>(buffer, |buffer| {
        let count = buffer.data.len().min(pixels.len());
        buffer.data[..count].copy_from_slice(&pixels[..count]);
      });
    }
  }
}

h!(queue_submit(scope, args, rv) {
  host::this_obj(scope, args)?;
  let buffers = sequence_items(scope, args.get(0), "Failed to execute 'submit' on 'GPUQueue': The provided value cannot be converted to a sequence.")?;
  for buffer in buffers {
    let Some(id) = object_id(scope, buffer) else { continue };
    let commands = host::data_mut::<Commands, _>(id, |commands| std::mem::take(&mut commands.0)).unwrap_or_default();
    commands.into_iter().for_each(execute);
  }
  Ok(())
});

h!(resolved_undefined(scope, args, rv) {
  host::this_obj(scope, args)?;
  let undefined = v8::undefined(scope).into();
  rv.set(resolved(scope, undefined));
  Ok(())
});

h!(resolved_null(scope, args, rv) {
  host::this_obj(scope, args)?;
  let null = v8::null(scope).into();
  rv.set(resolved(scope, null));
  Ok(())
});

h!(create_plain(scope, args, rv) {
  host::this_obj(scope, args)?;
  let iface = match member_name(args).as_str() {
    "createBindGroup" => "GPUBindGroup",
    "createBindGroupLayout" => "GPUBindGroupLayout",
    "createPipelineLayout" => "GPUPipelineLayout",
    "createQuerySet" => "GPUQuerySet",
    "createRenderBundleEncoder" => "GPURenderBundleEncoder",
    _ => "GPUSampler",
  };
  rv.set(create(scope, Labelled, iface).into());
  Ok(())
});

h!(ignored(scope, args, rv) {
  host::this_obj(scope, args)?;
  Ok(())
});

h!(get_label(scope, args, rv) {
  let id = host::this_obj(scope, args)?;
  match crate::impls::misc::member_cache(scope, id, "label") {
    Some(value) => rv.set(value),
    None => rv.set(v8_str(scope, "").into()),
  }
  Ok(())
});

h!(set_label(scope, args, rv) {
  let id = host::this_obj(scope, args)?;
  let label = arg_string(scope, args, 0)?;
  let value = v8_str(scope, &label).into();
  crate::impls::misc::cache_member(scope, id, "label", value);
  Ok(())
});

h!(context_canvas(scope, args, rv) {
  let canvas = host::this_data::<CanvasContext, _>(scope, args, |context| context.canvas)?;
  rv.set(owner_value(scope, canvas));
  Ok(())
});

h!(context_configure(scope, args, rv) {
  let given = args.get(0);
  let copy = v8::Object::new(scope);
  let set_text = |scope: &mut v8::PinScope<'s, 'i>, name: &str, fallback: &str| {
    let text = dict_string(scope, given, name).unwrap_or_else(|| fallback.to_string());
    let value = v8_str(scope, &text).into();
    set_prop(scope, copy, name, value);
  };
  let device = dict_value(scope, given, "device").ok_or_else(|| Throw::Type("Failed to execute 'configure' on 'GPUCanvasContext': Failed to read the 'device' property from 'GPUCanvasConfiguration': Required member is undefined.".into()))?;
  set_prop(scope, copy, "device", device);
  set_text(scope, "format", "bgra8unorm");
  let usage = number_member(scope, given, "usage", 16);
  let usage = v8::Integer::new_from_unsigned(scope, usage).into();
  set_prop(scope, copy, "usage", usage);
  let formats = match dict_value(scope, given, "viewFormats") {
    Some(list) => sequence_items(scope, list, "Failed to execute 'configure' on 'GPUCanvasContext': The provided value cannot be converted to a sequence.")?,
    None => Vec::new(),
  };
  let formats = v8::Array::new_with_elements(scope, &formats).into();
  set_prop(scope, copy, "viewFormats", formats);
  set_text(scope, "colorSpace", "srgb");
  let mode = dict_value(scope, given, "toneMapping").and_then(|mapping| dict_string(scope, mapping, "mode")).unwrap_or_else(|| "standard".into());
  let mapping = v8::Object::new(scope);
  let mode = v8_str(scope, &mode).into();
  set_prop(scope, mapping, "mode", mode);
  set_prop(scope, copy, "toneMapping", mapping.into());
  set_text(scope, "alphaMode", "opaque");
  let stored = v8::Global::new(scope, copy);
  host::this_data::<CanvasContext, _>(scope, args, |context| context.configuration = Some(stored))?;
  Ok(())
});

h!(context_configuration(scope, args, rv) {
  match host::this_data::<CanvasContext, _>(scope, args, |context| context.configuration.clone())? {
    Some(configuration) => rv.set(v8::Local::new(scope, &configuration).into()),
    None => rv.set_null(),
  }
  Ok(())
});

h!(context_unconfigure(scope, args, rv) {
  host::this_data::<CanvasContext, _>(scope, args, |context| context.configuration = None)?;
  Ok(())
});

h!(context_texture(scope, args, rv) {
  let (canvas, configuration) = host::this_data::<CanvasContext, _>(scope, args, |context| (context.canvas, context.configuration.clone()))?;
  let configuration = configuration.ok_or_else(|| Throw::Dom("InvalidStateError", "Failed to execute 'getCurrentTexture' on 'GPUCanvasContext': context is not configured".into()))?;
  let configuration: v8::Local<v8::Value> = v8::Local::new(scope, &configuration).into();
  let (width, height) = current_size(canvas);
  let texture = Texture { width, height, layers: 1, mips: 1, samples: 1, dimension: "2d".into(), format: dict_string(scope, configuration, "format").unwrap_or_default(), usage: number_member(scope, configuration, "usage", 16), drawn: None };
  rv.set(create(scope, texture, "GPUTexture").into());
  Ok(())
});

pub fn request_device<'s>(scope: &mut v8::PinScope<'s, '_>) -> v8::Local<'s, v8::Value> {
  if recorded_gpu("device").is_none_or(|device| !device.is_object()) {
    return rejected(scope, Throw::Dom("OperationError", "Failed to execute 'requestDevice' on 'GPUAdapter': The device could not be created.".into()));
  }
  let device = create_device(scope).into();
  resolved(scope, device)
}

pub fn entries() -> Vec<Entry> {
  use Kind::*;
  let mut list: Vec<Entry> = vec![
    ("GPUDevice", "createShaderModule", Method, create_shader_module),
    ("GPUDevice", "createRenderPipeline", Method, create_render_pipeline),
    ("GPUDevice", "createRenderPipelineAsync", Method, create_render_pipeline),
    ("GPUDevice", "createComputePipeline", Method, create_compute_pipeline),
    ("GPUDevice", "createComputePipelineAsync", Method, create_compute_pipeline),
    ("GPUDevice", "createTexture", Method, create_texture),
    ("GPUDevice", "createBuffer", Method, create_buffer),
    ("GPUDevice", "createCommandEncoder", Method, create_command_encoder),
    ("GPUDevice", "destroy", Method, ignored),
    ("GPUDevice", "pushErrorScope", Method, ignored),
    ("GPUDevice", "popErrorScope", Method, resolved_null),
    ("GPUTexture", "createView", Method, create_view),
    ("GPUTexture", "destroy", Method, ignored),
    ("GPUBuffer", "size", Get, buffer_size),
    ("GPUBuffer", "usage", Get, buffer_usage),
    ("GPUBuffer", "mapState", Get, buffer_map_state),
    ("GPUBuffer", "mapAsync", Method, buffer_map_async),
    ("GPUBuffer", "getMappedRange", Method, buffer_mapped_range),
    ("GPUBuffer", "unmap", Method, buffer_unmap),
    ("GPUBuffer", "destroy", Method, buffer_unmap),
    ("GPUCommandEncoder", "beginRenderPass", Method, begin_render_pass),
    ("GPUCommandEncoder", "beginComputePass", Method, begin_compute_pass),
    ("GPUCommandEncoder", "copyTextureToBuffer", Method, copy_texture_to_buffer),
    ("GPUCommandEncoder", "finish", Method, encoder_finish),
    ("GPURenderPassEncoder", "setPipeline", Method, pass_set_pipeline),
    ("GPURenderPassEncoder", "draw", Method, pass_draw),
    ("GPURenderPassEncoder", "drawIndexed", Method, pass_draw),
    ("GPURenderPassEncoder", "end", Method, pass_end),
    ("GPUComputePassEncoder", "setPipeline", Method, pass_set_pipeline),
    ("GPUComputePassEncoder", "end", Method, pass_end),
    ("GPUQueue", "submit", Method, queue_submit),
    ("GPUQueue", "onSubmittedWorkDone", Method, resolved_undefined),
    ("GPUCanvasContext", "canvas", Get, context_canvas),
    ("GPUCanvasContext", "configure", Method, context_configure),
    ("GPUCanvasContext", "getConfiguration", Method, context_configuration),
    ("GPUCanvasContext", "unconfigure", Method, context_unconfigure),
    ("GPUCanvasContext", "getCurrentTexture", Method, context_texture),
  ];
  for name in ["features", "limits", "adapterInfo", "lost", "queue"] {
    list.push(("GPUDevice", name, Get, device_member));
  }
  for name in ["createBindGroup", "createBindGroupLayout", "createPipelineLayout", "createQuerySet", "createRenderBundleEncoder", "createSampler"] {
    list.push(("GPUDevice", name, Method, create_plain));
  }
  for name in ["width", "height", "depthOrArrayLayers", "mipLevelCount", "sampleCount", "dimension", "format", "usage"] {
    list.push(("GPUTexture", name, Get, texture_member));
  }
  for name in ["setBindGroup", "setVertexBuffer", "setIndexBuffer", "setViewport", "setScissorRect", "setBlendConstant", "setStencilReference", "insertDebugMarker", "pushDebugGroup", "popDebugGroup"] {
    list.push(("GPURenderPassEncoder", name, Method, ignored));
  }
  for name in ["writeBuffer", "writeTexture", "copyExternalImageToTexture"] {
    list.push(("GPUQueue", name, Method, ignored));
  }
  for iface in ["GPUDevice", "GPUQueue", "GPUTexture", "GPUTextureView", "GPUBuffer", "GPUShaderModule", "GPURenderPipeline", "GPUComputePipeline", "GPUCommandEncoder", "GPUCommandBuffer", "GPURenderPassEncoder", "GPUComputePassEncoder", "GPUBindGroup", "GPUBindGroupLayout", "GPUPipelineLayout", "GPUSampler", "GPUQuerySet"] {
    list.push((iface, "label", Get, get_label));
    list.push((iface, "label", Set, set_label));
  }
  list
}
