use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;
use crate::back::solve::error::SolveError;
use CadENode as N;
use CadExpr as E;
type M<K,V> = BTreeMap<K,V>;
type S<T> = BTreeSet<T>;
type Best = M<EClassId,(E,usize)>;
type Xy = M<(i64,i64),usize>;
type Pt = (i64,i64,usize);
type Pat = (N,(i64,i64,i64),S<usize>);
type Pats = Vec<(EClassId,N,(i64,i64,i64),Vec<EClassId>)>;
const TI: i64 = 360_000;
const TF: f64 = 360_000.0;
const P32: f64 = 4_294_967_296.0;
#[derive(Clone,Copy,Debug,PartialEq,Eq,Hash,PartialOrd,Ord)]
pub struct EClassId(pub usize);
#[derive(Clone,Debug,PartialEq,Eq,Hash,PartialOrd,Ord)]
pub enum CadENode {
    Prim{kind:String,dim_a_um:i64,dim_b_um:i64},
    Translate{child:EClassId,dx_um:i64,dy_um:i64,dz_um:i64},
    RotateZ{child:EClassId,deg_mdeg:i64},
    Union(Vec<EClassId>),
    Cut{base:EClassId,tool:EClassId},
    LinearPattern{child:EClassId,count:u32,step_x_um:i64,step_y_um:i64},
    CircularPattern{child:EClassId,count:u32,radius_um:i64,start_mdeg:i64},
    DraftSymbol{iso_code:String,child:EClassId},
}
#[derive(Clone,Debug,PartialEq,Eq)]
pub enum CadExpr {
    Prim{kind:String,dim_a_um:i64,dim_b_um:i64},
    Translate{child:Box<E>,dx_um:i64,dy_um:i64,dz_um:i64},
    RotateZ{child:Box<E>,deg_mdeg:i64},
    Union(Vec<E>),
    Cut{base:Box<E>,tool:Box<E>},
    LinearPattern{child:Box<E>,count:u32,step_x_um:i64,step_y_um:i64},
    CircularPattern{child:Box<E>,count:u32,radius_um:i64,start_mdeg:i64},
    DraftSymbol{iso_code:String,child:Box<E>},
}
impl CadExpr {
    pub fn to_arcl_snippet(&self) -> String {
        let (s,m,d) = (|e:&Self| e.to_arcl_snippet(), |v| fmt_u(v,"mm"), |v| fmt_u(v,"deg"));
        match self {
            E::Prim{kind:k,dim_a_um:a,dim_b_um:b} => format!("prim(\"{k}\", {}, {})",m(*a),m(*b)),
            E::Translate{child:c,dx_um:x,dy_um:y,dz_um:z} => format!("translate({}, {}, {}, {})",s(c),m(*x),m(*y),m(*z)),
            E::RotateZ{child:c,deg_mdeg:a} => format!("rotate_z({}, {})",s(c),d(*a)),
            E::Union(xs) => format!("union([{}])",xs.iter().map(s).collect::<Vec<_>>().join(", ")),
            E::Cut{base:b,tool:t} => format!("cut({}, {})",s(b),s(t)),
            E::LinearPattern{child:c,count:n,step_x_um:x,step_y_um:y} => format!("linear_pattern({}, {n}, {}, {})",s(c),m(*x),m(*y)),
            E::CircularPattern{child:c,count:n,radius_um:r,start_mdeg:a} => format!("circular_pattern({}, {n}, {}, {})",s(c),m(*r),d(*a)),
            E::DraftSymbol{iso_code:i,child:c} => format!("draft_symbol(\"{i}\", {})",s(c)),
        }
    }
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum ExtractMode { CompactParametric, SemanticDrafting }
#[derive(Clone,Debug,Default)]
pub struct CadEGraph { uf:Vec<usize>, classes:M<EClassId,S<N>>, memo:M<N,EClassId> }
impl CadEGraph {
    pub const fn new() -> Self { Self{uf:Vec::new(),classes:M::new(),memo:M::new()} }
    pub fn class_count(&self) -> usize { self.classes.len() }
    pub fn node_count(&self) -> usize { self.classes.values().map(S::len).sum() }
    pub fn find(&self, id: EClassId) -> EClassId { uf_find(&self.uf, id) }
    pub fn add_node(&mut self, node: N) -> EClassId {
        let c = canon(&self.uf, node);
        if let Some(&id) = self.memo.get(&c) { return self.find(id); }
        let id = EClassId(self.uf.len());
        self.uf.push(id.0);
        self.classes.insert(id, S::from([c.clone()]));
        self.memo.insert(c, id);
        id
    }
    pub fn add_expr(&mut self, e: &E) -> EClassId {
        let n = match e {
            E::Prim{kind:k,dim_a_um:a,dim_b_um:b} => N::Prim{kind:k.clone(),dim_a_um:*a,dim_b_um:*b},
            E::Translate{child:c,dx_um:x,dy_um:y,dz_um:z} => N::Translate{child:self.add_expr(c),dx_um:*x,dy_um:*y,dz_um:*z},
            E::RotateZ{child:c,deg_mdeg:a} => N::RotateZ{child:self.add_expr(c),deg_mdeg:*a},
            E::Union(xs) => N::Union(xs.iter().map(|x| self.add_expr(x)).collect()),
            E::Cut{base:b,tool:t} => { let (bi,ti)=(self.add_expr(b),self.add_expr(t)); N::Cut{base:bi,tool:ti} }
            E::LinearPattern{child:c,count:n,step_x_um:x,step_y_um:y} => N::LinearPattern{child:self.add_expr(c),count:*n,step_x_um:*x,step_y_um:*y},
            E::CircularPattern{child:c,count:n,radius_um:r,start_mdeg:a} => N::CircularPattern{child:self.add_expr(c),count:*n,radius_um:*r,start_mdeg:*a},
            E::DraftSymbol{iso_code:i,child:c} => N::DraftSymbol{iso_code:i.clone(),child:self.add_expr(c)},
        };
        self.add_node(n)
    }
    pub fn union(&mut self, a: EClassId, b: EClassId) -> EClassId {
        let (ra,rb) = (self.find(a),self.find(b));
        if ra == rb { return ra; }
        let (k,d) = if ra.0<rb.0 {(ra,rb)} else {(rb,ra)};
        if let Some(s) = self.uf.get_mut(d.0) { *s = k.0; }
        if let Some(ds) = self.classes.remove(&d) && let Some(ks) = self.classes.get_mut(&k) { ks.extend(ds); }
        k
    }
    pub fn rebuild(&mut self) {
        loop {
            let (mut memo,mut cls,mut ms) = (M::new(),M::<EClassId,S<N>>::new(),Vec::new());
            for (&id,ns) in &self.classes {
                let r = self.find(id);
                let dst = cls.entry(r).or_default();
                for n in ns {
                    let c = canon(&self.uf, n.clone());
                    if let Some(&p) = memo.get(&c) { if p!=r { ms.push((p,r)); } } else { memo.insert(c.clone(),r); }
                    dst.insert(c);
                }
            }
            (self.classes,self.memo) = (cls,memo);
            if ms.is_empty() { break; }
            for (a,b) in ms { self.union(a,b); }
        }
    }
    pub fn saturate(&mut self, max_iters: usize) -> usize {
        let mut it = 0;
        for _ in 0..max_iters {
            let sz = (self.class_count(),self.node_count());
            let (mut us,mut adds,mut pats) = (Vec::new(),Vec::new(),Vec::new());
            for (&id,ns) in &self.classes { for n in ns { rw(self,id,n,&mut us,&mut adds,&mut pats); } }
            for (t,n) in adds { let ni = self.add_node(n); us.push((t,ni)); }
            for (uid,pat,off,mut rest) in pats {
                let mut h = self.add_node(pat);
                if off != (0,0,0) { h = self.add_node(N::Translate{child:h,dx_um:off.0,dy_um:off.1,dz_um:off.2}); }
                if !rest.is_empty() { rest.push(h); h = self.add_node(N::Union(rest)); }
                us.push((uid,h));
            }
            for (a,b) in us { self.union(a,b); }
            self.rebuild();
            it += 1;
            if (self.class_count(),self.node_count()) == sz { break; }
        }
        it
    }
    pub fn extract_best(&self, root: EClassId, mode: ExtractMode) -> Result<(E,usize), SolveError> {
        let raw = relax(&self.classes, M::new(), None, mode);
        let best = if mode==ExtractMode::CompactParametric {raw} else {relax(&self.classes,raw.clone(),Some(&raw),mode)};
        best.get(&self.find(root)).cloned().ok_or_else(|| SolveError::InvalidStackup{detail:"unreachable CAD root".into()})
    }
}
fn uf_find(uf: &[usize], mut id: EClassId) -> EClassId {
    while let Some(&p) = uf.get(id.0) { if p==id.0 {break;} id = EClassId(p); }
    id
}
fn canon(uf: &[usize], n: N) -> N {
    let f = |c| uf_find(uf,c);
    match n {
        N::Prim{..} => n,
        N::Translate{child:c,dx_um:x,dy_um:y,dz_um:z} => N::Translate{child:f(c),dx_um:x,dy_um:y,dz_um:z},
        N::RotateZ{child:c,deg_mdeg:a} => N::RotateZ{child:f(c),deg_mdeg:a},
        N::Union(mut xs) => { xs.iter_mut().for_each(|x| *x=f(*x)); xs.sort_unstable(); xs.dedup(); N::Union(xs) }
        N::Cut{base:b,tool:t} => N::Cut{base:f(b),tool:f(t)},
        N::LinearPattern{child:c,count:k,step_x_um:x,step_y_um:y} => N::LinearPattern{child:f(c),count:k,step_x_um:x,step_y_um:y},
        N::CircularPattern{child:c,count:k,radius_um:r,start_mdeg:a} => N::CircularPattern{child:f(c),count:k,radius_um:r,start_mdeg:a},
        N::DraftSymbol{iso_code:i,child:c} => N::DraftSymbol{iso_code:i,child:f(c)},
    }
}
fn rw(eg: &CadEGraph, id: EClassId, n: &N, us: &mut Vec<(EClassId,EClassId)>, adds: &mut Vec<(EClassId,N)>, pats: &mut Pats) {
    match n {
        N::Translate{child:c,dx_um:bx,dy_um:by,dz_um:bz} => {
            if (*bx,*by,*bz)==(0,0,0) { us.push((id,*c)); }
            for cn in eg.classes.get(&eg.find(*c)).into_iter().flatten() {
                if let N::Translate{child:i,dx_um:ax,dy_um:ay,dz_um:az}=cn
                    && let (Some(x),Some(y),Some(z))=(ax.checked_add(*bx),ay.checked_add(*by),az.checked_add(*bz))
                { adds.push((id,N::Translate{child:*i,dx_um:x,dy_um:y,dz_um:z})); }
            }
        }
        N::RotateZ{child:c,deg_mdeg:a} if a.rem_euclid(TI)==0 => us.push((id,*c)),
        N::Prim{kind,..} => if let Some(i)=iso_code(kind) { adds.push((id,N::DraftSymbol{iso_code:i.into(),child:id})); },
        N::Union(xs) => {
            if let Some(&o)=xs.first() && xs.len()==1 { us.push((id,o)); return; }
            let (mut fl,mut chg) = (Vec::new(),false);
            for &x in xs {
                let r = eg.find(x);
                if let Some(s) = eg.classes.get(&r).and_then(|ns| ns.iter().find_map(|m| if let N::Union(s)=m {Some(s)} else {None})) {
                    fl.extend(s.iter().map(|&k| eg.find(k))); chg=true;
                } else { fl.push(r); }
            }
            if chg { adds.push((id,N::Union(fl))); }
            find_pats(eg,id,xs,pats);
        }
        _ => {}
    }
}
fn find_pats(eg:&CadEGraph,uid:EClassId,xs:&[EClassId],pats:&mut Pats){
    let mut g:M<(EClassId,i64),Vec<Pt>>=M::new();
    for (i,&x) in xs.iter().enumerate(){
        for n in eg.classes.get(&eg.find(x)).into_iter().flatten(){
            if let N::Translate{child:c,dx_um:dx,dy_um:dy,dz_um:dz}=n{g.entry((eg.find(*c),*dz)).or_default().push((*dx,*dy,i));}
        }
    }
    for c in g.keys().copied().filter(|k|k.1==0).map(|k|k.0).collect::<Vec<_>>(){
        for (i,&x) in xs.iter().enumerate(){
            if eg.find(x)==c&&let Some(ps)=g.get_mut(&(c,0))&&!ps.iter().any(|p|p.2==i){ps.push((0,0,i));}
        }
    }
    for ((c,z),ps) in g{
        if ps.len()<3{continue;}
        let mut map=Xy::new();
        for (x,y,i) in ps{map.entry((x,y)).or_insert(i);}
        for (p,off,used) in [find_lin(c,z,&map),find_circ(c,z,&map)].into_iter().flatten(){
            pats.push((uid,p,off,xs.iter().enumerate().filter(|(i,_)|!used.contains(i)).map(|(_,&e)|e).collect()));
        }
    }
}
fn relax(cls:&M<EClassId,S<N>>,mut best:Best,raw:Option<&Best>,mode:ExtractMode)->Best{
    loop{
        let mut chg=false;
        for (&id,ns) in cls{
            for n in ns{
                if raw.is_none()&&matches!(n,N::DraftSymbol{..}){continue;}
                if let Some(c)=eval(n,&best,raw.unwrap_or(&best),mode)&&best.get(&id).is_none_or(|(_,cur)|c.1<*cur){best.insert(id,c);chg=true;}
            }
        }
        if !chg{break;}
    }
    best
}
fn eval(n:&N,b:&Best,raw:&Best,mode:ExtractMode)->Option<(E,usize)>{
    let dr=mode==ExtractMode::SemanticDrafting;
    let g=|m:&Best,id:&EClassId|m.get(id).map(|(e,c)|(Box::new(e.clone()),*c));
    Some(match n{
        N::Prim{kind:k,dim_a_um:x,dim_b_um:y}=>(E::Prim{kind:k.clone(),dim_a_um:*x,dim_b_um:*y},if dr&&iso_code(k).is_some(){20}else{1}),
        N::Translate{child:c,dx_um:x,dy_um:y,dz_um:z}=>{let(e,k)=g(b,c)?;(E::Translate{child:e,dx_um:*x,dy_um:*y,dz_um:*z},k+1)}
        N::RotateZ{child:c,deg_mdeg:a}=>{let(e,k)=g(b,c)?;(E::RotateZ{child:e,deg_mdeg:*a},k+1)}
        N::Union(xs)=>{let(mut es,mut k)=(Vec::with_capacity(xs.len()),1_usize);for x in xs{let(e,c)=b.get(x)?;es.push(e.clone());k=k.saturating_add(*c);}(E::Union(es),k)}
        N::Cut{base:x,tool:t}=>{let((be,bc),(te,tc))=(g(b,x)?,g(b,t)?);(E::Cut{base:be,tool:te},bc+tc+1)}
        N::LinearPattern{child:c,count:k,step_x_um:x,step_y_um:y}=>{let(e,m)=g(b,c)?;(E::LinearPattern{child:e,count:*k,step_x_um:*x,step_y_um:*y},m+1)}
        N::CircularPattern{child:c,count:k,radius_um:r,start_mdeg:a}=>{let(e,m)=g(b,c)?;(E::CircularPattern{child:e,count:*k,radius_um:*r,start_mdeg:*a},m+1)}
        N::DraftSymbol{iso_code:i,child:c}=>{let(e,rc)=g(raw,c)?;(E::DraftSymbol{iso_code:i.clone(),child:e},if dr{2}else{rc+100})}
    })
}
fn find_lin(child:EClassId,z0:i64,map:&Xy)->Option<Pat>{
    let cs:Vec<_>=map.keys().copied().collect();
    let mut best:Option<(i64,i64,i64,i64,S<usize>)>=None;
    for (k,&(x0,y0)) in cs.iter().enumerate(){
        for &(x1,y1) in cs.iter().skip(k+1){
            let(Some(dx),Some(dy))=(x1.checked_sub(x0),y1.checked_sub(y0))else{continue};
            if (dx,dy)==(0,0){continue;}
            if let(Some(px),Some(py))=(x0.checked_sub(dx),y0.checked_sub(dy))&&map.contains_key(&(px,py)){continue;}
            let(mut used,mut cx,mut cy)=(S::new(),x0,y0);
            while let Some(&i)=map.get(&(cx,cy)){used.insert(i);let(Some(nx),Some(ny))=(cx.checked_add(dx),cy.checked_add(dy))else{break};(cx,cy)=(nx,ny);}
            if used.len()>=3&&best.as_ref().is_none_or(|b|used.len()>b.4.len()){best=Some((x0,y0,dx,dy,used));}
        }
    }
    let(x0,y0,dx,dy,used)=best?;
    Some((N::LinearPattern{child,count:u32::try_from(used.len()).ok()?,step_x_um:dx,step_y_um:dy},(x0,y0,z0),used))
}
fn find_circ(child:EClassId,z0:i64,map:&Xy)->Option<Pat>{
    if map.len()<3{return None;}
    let nf=i64_f(i64::try_from(map.len()).ok()?);
    let(sx,sy)=map.keys().fold((0.0,0.0),|(a,b),&(x,y)|(a+i64_f(x),b+i64_f(y)));
    let(cx,cy)=if(sx/nf).hypot(sy/nf)<2.0{(0,0)}else{(f_i64(sx/nf)?,f_i64(sy/nf)?)};
    let(mut rs,mut ag,mut used)=(Vec::new(),Vec::new(),S::new());
    for(&(x,y),&i) in map{
        let(rx,ry)=(i64_f(x)-i64_f(cx),i64_f(y)-i64_f(cy));let r=rx.hypot(ry);
        if r<1.0{return None;}
        rs.push(r);ag.push((ry.atan2(rx)*TF/TAU).rem_euclid(TF));used.insert(i);
    }
    let rm=rs.iter().sum::<f64>()/nf;
    if rs.iter().any(|&r|(r-rm).abs()>5.0_f64.max(rm*1e-4)){return None;}
    ag.sort_by(f64::total_cmp);
    for k in 0..ag.len(){if((*ag.get((k+1)%ag.len())?-*ag.get(k)?).rem_euclid(TF)-TF/nf).abs()>100.0{return None;}}
    Some((N::CircularPattern{child,count:u32::try_from(used.len()).ok()?,radius_um:f_i64(rm)?,start_mdeg:f_i64(*ag.first()?)?.rem_euclid(TI)},(cx,cy,z0),used))
}
fn iso_code(k: &str) -> Option<&'static str> {
    match k { "gear_teeth"|"worm_thread" => Some("ISO 2203"), "bearing_30307" => Some("ISO 8826"), "hex_bolt" => Some("ISO 6410-1"), _ => None }
}
fn fmt_u(v: i64, u: &str) -> String {
    let (a,s) = (v.unsigned_abs(), if v<0 {"-"} else {""});
    if a%1_000==0 { format!("{s}{}{u}",a/1_000) } else { format!("{s}{}.{:03}{u}",a/1_000,a%1_000) }
}
fn i64_f(v:i64)->f64{
    let (mut r,mut s,mut a)=(v.unsigned_abs(),1.0,0.0);
    while r>0{a+=f64::from(u32::try_from(r&0xFFFF_FFFF).unwrap_or(0))*s;r>>=32;s*=P32;}
    if v<0{-a}else{a}
}
fn f_i64(v:f64)->Option<i64>{
    let r=v.round();let b=r.to_bits();let e=i32::try_from((b>>52)&0x7FF).ok()?-1023;
    if !r.is_finite()||e<0{return r.is_finite().then_some(0);}
    let mt=(b&((1_u64<<52)-1))|(1_u64<<52);
    let m=if e>=52{u32::try_from(e-52).ok().and_then(|sh|(sh<12).then(||mt<<sh))?}else{mt>>u32::try_from(52-e).ok()?};
    if b>>63!=0{if m==1_u64<<63{Some(i64::MIN)}else{i64::try_from(m).ok().map(|x|-x)}}else{i64::try_from(m).ok()}
}
