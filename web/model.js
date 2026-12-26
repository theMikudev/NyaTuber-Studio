import * as T from 'three';
import eyeMotion from './eye-motion.json';

// Each elastic channel belongs to exactly one iris layer and side. Filtering
// here also prevents a similarly named cheek or lid target from moving.
const eyeOwner=new Map();
for(const {part,down,up} of eyeMotion)for(const side of ['.L','.R']){
  const name='Iris | '+part+side;
  eyeOwner.set(down+side,name);
  eyeOwner.set(up+side,name);
}

// This reader is intentionally narrow. AOI is a self-contained glTF 2.0 binary
// with identity mesh nodes, a shared armature and packed vertex paint. Combining
// the primitives lets us draw the figure and optional ink in two draw calls.
function readBinary(bytes) {
  // Rust has already checked the NYATUBE signature, size, CRC, rig, and all
  // byte ranges. Receive a fresh ArrayBuffer, never an offset into a package.
  const head = new DataView(bytes.buffer);
  const jsonEnd = 20 + head.getUint32(12,true);
  const doc = JSON.parse(new TextDecoder().decode(bytes.subarray(20,jsonEnd)));
  const types = {5121:Uint8Array,5123:Uint16Array,5125:Uint32Array,5126:Float32Array};
  const width = {SCALAR:1,VEC3:3,VEC4:4,MAT4:16};
  const data = i => {
    const a=doc.accessors[i], v=doc.bufferViews[a.bufferView];
    if (v.byteStride || a.sparse || !types[a.componentType] || !width[a.type])
      throw Error('Unsupported AOI attribute '+i);
    return new types[a.componentType](bytes.buffer,jsonEnd+8+(v.byteOffset||0)+(a.byteOffset||0),a.count*width[a.type]);
  };
  return {doc,data};
}

function skeleton(scene,{doc,data}) {
  const skin=doc.skins[0], matrix=data(skin.inverseBindMatrices);
  const nodes=skin.joints.map(i=>doc.nodes[i]);
  const bones=nodes.map(n=>{
    const b=new T.Bone();
    b.name=n.name;
    if(n.translation) b.position.fromArray(n.translation);
    if(n.rotation) b.quaternion.fromArray(n.rotation).normalize();
    if(n.scale) b.scale.fromArray(n.scale);
    b.userData.rest=b.quaternion.clone();
    return b;
  });
  const byIndex=new Map(skin.joints.map((id,i)=>[id,bones[i]]));
  const byName=new Map(bones.map(b=>[b.name,b]));
  for (const [i,n] of nodes.entries()) for(const child of n.children||[])
    if(byIndex.has(child)) bones[i].add(byIndex.get(child));
  for (const b of bones) if(!b.parent) scene.add(b);
  scene.updateMatrixWorld(true);
  const inverses=bones.map((_,i)=>new T.Matrix4().fromArray(matrix,i*16));
  return {skin:new T.Skeleton(bones,inverses),bones,byName};
}

function batch({doc,data}) {
  const all=[];
  let count=0,tri=0,edge=0,small=0,rim=0;
  for (const node of doc.nodes) {
    if(node.mesh==null) continue;
    const mesh=doc.meshes[node.mesh], ink=node.extras?.inkWidth||0;
    for(const primitive of mesh.primitives) {
      const n=doc.accessors[primitive.attributes.POSITION].count;
      const length=doc.accessors[primitive.indices].count;
      const preview=primitive.extras?.previewIndices??primitive.indices;
      const reduced=doc.accessors[preview].count;
      small+=reduced;
      if(ink)rim+=reduced;
      all.push({primitive,preview,ink,n,start:count,names:mesh.extras?.targetNames,owner:mesh.name});
      count+=n;
      tri+=length;
      if(ink)edge+=length;
    }
  }
  const geo=new T.BufferGeometry(), hull=new T.BufferGeometry();
  const add=(name,C,size,normalized=false)=>{
    const a=new T.BufferAttribute(new C(count*size),size,normalized);
    geo.setAttribute(name,a);
    hull.setAttribute(name,a);
    return a;
  };
  const pos=add('position',Float32Array,3);
  const norm=add('normal',Float32Array,3);
  const color=add('paint',Uint16Array,4,true);
  const joint=add('skinIndex',doc.skins[0].joints.length>255?Uint16Array:Uint8Array,4);
  const weight=add('skinWeight',Uint16Array,4,true);
  const width=add('inkWidth',Float32Array,1);
  const indices=new Uint32Array(tri), edges=new Uint32Array(edge);
  const quick=small<tri?new Uint32Array(small):null;
  const border=quick?new Uint32Array(rim):null;
  let qi=0,bi=0;
  const morphs=[];
  let index=0, line=0;
  for(const {primitive:p,preview,n,ink,start,names,owner} of all){
    const attrs=p.attributes;
    pos.array.set(data(attrs.POSITION),3*start);
    norm.array.set(data(attrs.NORMAL),3*start);
    color.array.set(data(attrs.COLOR_0),4*start);
    joint.array.set(data(attrs.JOINTS_0),4*start);
    weight.array.set(data(attrs.WEIGHTS_0),4*start);
    width.array.fill(ink,start,start+n);
    const I=data(p.indices);
    for(let i=0;i<I.length;i++)indices[index+i]=start+I[i];
    if(ink){
      edges.set(indices.subarray(index,index+I.length),line);
      line+=I.length;
    }
    index+=I.length;
    if(quick){
      const ids=data(preview);
      for(let i=0;i<ids.length;i++)quick[qi+i]=start+ids[i];
      if(ink){border.set(quick.subarray(qi,qi+ids.length),bi);bi+=ids.length}
      qi+=ids.length;
    }
    if (p.targets?.length) {
      // Only keep the small parts that morph. The original GLB buffer can
      // then be released as soon as the geometry has been constructed.
      const offset=3*start, end=3*(start+n);
      morphs.push({
        offset, pos:pos.array.slice(offset,end), norm:p.targets.some(m=>m.NORMAL!=null)?norm.array.slice(offset,end):null,
        targets:p.targets.flatMap((m,i)=>{
          const name=names[i],expected=eyeOwner.get(name);
          if((expected||owner.startsWith('Iris | '))&&owner!==expected)return [];
          return [{name,last:0,pos:data(m.POSITION).slice(),norm:m.NORMAL!=null?data(m.NORMAL).slice():null}];
        })
      });
    }
  }
  geo.setIndex(new T.BufferAttribute(indices,1));
  hull.setIndex(new T.BufferAttribute(edges,1));
  // During a front-facing expression the only changing triangles are in a small
  // patch of the face. Keep all layers that could cover that patch in each
  // preset. These two light index lists reuse the same skinned attributes.
  function indexed(source,ids){
    if(!ids)return source;
    const lod=new T.BufferGeometry();
    for(const [key,a] of Object.entries(source.attributes))lod.setAttribute(key,a);
    lod.setIndex(new T.BufferAttribute(ids,1));
    return lod;
  }
  const previewBase=indexed(geo,quick),previewEdge=indexed(hull,border);
  function portrait(source) {
    const crop=new T.BufferGeometry();
    for(const [key,a] of Object.entries(source.attributes))crop.setAttribute(key,a);
    const src=source.index.array, xyz=pos.array;
    const dest=new Uint32Array(src.length);
    let count=0;
    const near=i=>xyz[3*i+1]>1.385&&xyz[3*i+1]<1.645&&Math.abs(xyz[3*i])<.205;
    for(let i=0;i<src.length;i+=3) {
      if(near(src[i])||near(src[i+1])||near(src[i+2])){
        dest[count++]=src[i];dest[count++]=src[i+1];dest[count++]=src[i+2];
      }
    }
    crop.setIndex(new T.BufferAttribute(dest.slice(0,count),1));
    return crop;
  }
  const portraitBase=portrait(geo),portraitEdge=portrait(hull);
  function blend(values) {
    let changed=false,normals=false;
    for(const m of morphs) {
      if(!m.targets.some(t=>t.last!==(values[t.name]||0))) continue;
      changed=true;
      const offset=m.offset;
      pos.array.set(m.pos,offset);
      if(m.norm){norm.array.set(m.norm,offset);normals=true}
      for(const t of m.targets) {
        const w=t.last=values[t.name]||0;
        if(!w) continue;
        for(let i=0;i<t.pos.length;i++) pos.array[offset+i]+=w*t.pos[i];
        if(t.norm)for(let i=0;i<t.norm.length;i++) norm.array[offset+i]+=w*t.norm[i];
      }
      // Three merges overlapping ranges, so multiple slider inputs before a
      // frame never invalidate a still-pending buffer update.
      pos.addUpdateRange(offset,m.pos.length);
      if(m.norm)norm.addUpdateRange(offset,m.norm.length);
    }
    if(changed)pos.needsUpdate=true;
    if(normals)norm.needsUpdate=true;
  }
  return {geo,hull,portraitBase,portraitEdge,previewBase,previewEdge,blend};
}

const vertexShader=`
  #include <skinning_pars_vertex>
  attribute float inkWidth;
  #ifndef DRAW_INK
    uniform float chosen;
    attribute vec4 paint;
    varying vec3 pigment;
    varying float influence;
  #endif
  void main() {
    // Fetch only nonzero influences. Most vertices use one or two joints.
    mat4 skin=getBoneMatrix(skinIndex.x)*skinWeight.x;
    if(skinWeight.y>0.)skin+=getBoneMatrix(skinIndex.y)*skinWeight.y;
    if(skinWeight.z>0.)skin+=getBoneMatrix(skinIndex.z)*skinWeight.z;
    if(skinWeight.w>0.)skin+=getBoneMatrix(skinIndex.w)*skinWeight.w;
    vec3 p=position;
    #ifdef DRAW_INK
      p+=normal*inkWidth;
    #else
      float facing=abs(normalize(normalMatrix * mat3(skin) * normal).z);
      float rim=1.0-clamp(facing,0.0,1.0);
      pigment=paint.rgb+vec3(.018,.031,.04)*rim*rim*rim*smoothstep(.0001,.001,inkWidth);
      influence=dot(skinWeight,vec4(1.)-step(vec4(.5),abs(skinIndex-vec4(chosen))));
    #endif
    vec4 view=modelViewMatrix*(skin*vec4(p,1.));
    #ifdef DRAW_INK
      // Set the hull just behind the paint so it cannot pepper shallow
      // surfaces with black dots at grazing angles or when zoomed out.
      view.z-=min(.00048,inkWidth*.50);
    #endif
    gl_Position=projectionMatrix*view;
  }`;
const fragmentShader=`
  #ifndef DRAW_INK
    uniform float chosen;
    varying vec3 pigment;
    varying float influence;
    vec3 gradient(float x){
      vec3 a=vec3(.025,.041,.102), b=vec3(.04,.212,.791), c=vec3(.0056,.665,.591);
      vec3 d=vec3(.939,.76,.08), e=vec3(.965,.046,.138);
      return x<.25?mix(a,b,x*4.):x<.5?mix(b,c,x*4.-1.):x<.75?mix(c,d,x*4.-2.):mix(d,e,x*4.-3.);
    }
  #endif
  void main(){
    #ifdef DRAW_INK
      gl_FragColor=vec4(.008,.010,.030,1.);
    #else
      gl_FragColor=vec4(chosen<0.?pigment:gradient(influence),1.);
    #endif
    #include <colorspace_fragment>
  }`;

export function loadAOI(scene,bytes) {
  const source=readBinary(bytes);
  const {skin,bones,byName}=skeleton(scene,source);
  const {geo,hull,portraitBase,portraitEdge,previewBase,previewEdge,blend}=batch(source);
  const chosen={value:-1};
  const create=(g,ink)=>{
    const material=new T.ShaderMaterial({
      vertexShader,fragmentShader,uniforms:{chosen},defines:ink?{DRAW_INK:1}:{},
      side:ink?T.BackSide:T.DoubleSide
    });
    const m=new T.SkinnedMesh(g,material);
    m.bind(skin,new T.Matrix4());
    m.frustumCulled=false;
    m.renderOrder=ink?1:0;
    scene.add(m);
    return m;
  };
  const figure=create(geo,false), outline=create(hull,true);
  // Scissoring is restricted to fixed front views without manual joint
  // overrides. A moving camera or an arbitrary pose always uses the complete
  // meshes. Projection margins cover the largest eye, brow, lip and cheek offsets.
  function renderFace(renderer,camera){
    const lo=new T.Vector3(-.119,1.414,0).project(camera);
    const hi=new T.Vector3( .119,1.597,0).project(camera);
    const w=renderer.domElement.width,h=renderer.domElement.height;
    const x=Math.max(0,Math.floor((lo.x+1)*w/2)-1), y=Math.max(0,Math.floor((lo.y+1)*h/2)-1);
    const right=Math.min(w,Math.ceil((hi.x+1)*w/2)+1), top=Math.min(h,Math.ceil((hi.y+1)*h/2)+1);
    if(right<=x||top<=y)return;
    renderer.setScissor(x,y,right-x,top-y);
    renderer.setScissorTest(true);
    figure.geometry=portraitBase;
    outline.geometry=portraitEdge;
    try{renderer.render(scene,camera)}finally{
      renderer.setScissorTest(false);
      figure.geometry=geo;
      outline.geometry=hull;
    }
  }
  function detail(preview){
    figure.geometry=preview?previewBase:geo;
    outline.geometry=preview?previewEdge:hull;
  }
  return {bones,byName,blend,chosen,figure,outline,renderFace,detail};
}
