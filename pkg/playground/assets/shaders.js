const NOISE=`
float hash(ivec2 p){uint h=uint(p.x)*374761393u+uint(p.y)*668265263u;h=(h^(h>>13))*1274126177u;h=h^(h>>16);return float(h)/4294967296.;}
float vn(vec2 p){ivec2 i=ivec2(floor(p));vec2 f=fract(p);f=f*f*(3.-2.*f);return mix(mix(hash(i),hash(i+ivec2(1,0)),f.x),mix(hash(i+ivec2(0,1)),hash(i+ivec2(1,1)),f.x),f.y);}
float fbm(vec2 p){return vn(p)*.55+vn(p*2.1+vec2(9.,0.))*.28+vn(p*4.3+vec2(0.,5.))*.17;}`;
const VS=`#version 300 es
precision highp float;layout(location=0)in vec3 p;layout(location=1)in vec2 o;layout(location=2)in vec2 s;uniform mat4 V,PM,W;uniform float U;out vec3 vN,vW,vO,vM;out float vZ;out vec2 vS;
void main(){vec4 w=W*vec4(p,1.);vec3 n=vec3(o,1.-abs(o.x)-abs(o.y));float t=max(-n.z,0.);n.x+=n.x>=0.?-t:t;n.y+=n.y>=0.?-t:t;vM=n;vN=mat3(W)*normalize(n);vW=w.xyz;vO=p*U;vS=s;vec4 v=V*w;vZ=-v.z;gl_Position=PM*v;}`;
const GS=`#version 300 es
precision highp float;precision highp int;precision highp sampler2DShadow;in vec3 vN,vW,vO,vM;in float vZ;in vec2 vS;layout(location=0)out vec4 g0;layout(location=1)out vec4 g1;layout(location=2)out vec4 g2;
uniform vec3 E,K,A,B;uniform float I,L,Y,J;uniform mat4 Z;uniform sampler2DShadow H;uniform int M;
${NOISE}
float box(vec2 q,vec4 b,float s){return smoothstep(b.x-s,b.x+s,q.x)*(1.-smoothstep(b.y-s,b.y+s,q.x))*smoothstep(b.z-s,b.z+s,q.y)*(1.-smoothstep(b.w-s,b.w+s,q.y));}
vec2 around(vec3 d){float c=cos(Y),n=sin(Y);d=vec3(c*d.x+n*d.z,d.y,-n*d.x+c*d.z);return vec2(atan(d.z,d.x)/6.2831853+.5,asin(clamp(d.y,-1.,1.))/3.1415927+.5);}
float lamps(vec2 q,float s){return 7.*box(q,vec4(.05,.22,.62,.92),s)+13.*box(q,vec4(.29,.33,.35,.9),s)*.032/(s+.02)+5.*box(q,vec4(.55,.75,.70,.97),s)+11.*box(q,vec4(.80,.825,.3,.85),s)*.032/(s+.02)+6.*box(q,vec4(.42,.5,.8,.98),s);}
float env(vec3 d,float r){vec2 q=around(d);return .03+.13*q.y+lamps(q,.012+r*.13);}
float room(vec3 d,float r){vec2 q=around(d);float s=.012+r*.13,g=mix(.62,.20,smoothstep(-.55-r*.3,.05+r*.3,d.y));g*=mix(.10,1.,smoothstep(.0,.30+r*.4,abs(d.y-.06)));g=mix(g,.80,.45*smoothstep(.35,1.,d.y));return g+lamps(q,s)*.40;}
float aces(float x){return clamp(x*(2.51*x+.03)/(x*(2.43*x+.59)+.14),0.,1.);}
void main(){vec3 n=normalize(vN),v=normalize(E-vW);if(dot(n,v)<0.)n=-n;vec3 flatN=n;
 vec4 q=Z*vec4(vW+n*.004,1.);vec3 u=q.xyz*.5+.5;float sh=0.;for(int i=0;i<16;i++){float a=float(i)*2.4;sh+=texture(H,vec3(u.xy+vec2(cos(a),sin(a))*sqrt(float(i)+.5)/2600.,u.z-.0009));}sh/=16.;
 float f=pow(1.-max(dot(n,v),0.),5.),nl=max(dot(n,K),0.),e=env(reflect(-v,n),A.y),d=.25+.15*n.y+.10*max(-n.y,0.),hs=pow(max(dot(n,normalize(K+v)),0.),mix(180.,18.,A.y));
 float lum=A.x*(d*(.55+.45*sh)+nl*sh*.95)*(1.-.62*A.z)+mix(A.x,1.,f*.7)*(e*.34*(.42+.58*sh)+hs*sh*1.6)*mix(.25,1.,A.z);
 g0=vec4(flatN,vZ);g1=vec4(aces(lum*1.05),J>1.5?max(vS.y,L):J>.5?.01+max(L,0.)*vS.x+max(-L,0.)*vS.y:0.,I,float(M)+1.);
 vec3 an=abs(vM);vec2 w=an.x>an.y&&an.x>an.z?vO.yz:an.y>an.z?vO.zx:vO.xy;float r=A.y,coat=0.;vec3 b=B,glow=vec3(0.);
 if(M==2){vec3 j=vec3(vn(w*170.),vn(w*170.+37.),vn(w*170.+91.))-.5;n=normalize(n+j*.34);b*=.8+.4*vn(w*60.);}
 if(M==5||M==1||M==0){float g=vn(vec2(w.x*14.,w.y*520.))-.5;r+=g*.10;n=normalize(n+vec3(g)*(M==5?.05:.022));}
 if(M==6){float t=pow(1.-abs(dot(n,v)),.75);b=mix(mix(vec3(.10,.12,.62),vec3(.06,.46,.72),smoothstep(.05,.38,t)),mix(vec3(.62,.28,.62),vec3(.92,.62,.24),smoothstep(.62,.9,t)),smoothstep(.36,.66,t));}
 if(M==10){vec2 c=floor(w*64.);float tw=mod(c.x+c.y,4.);b*=tw<2.?1.9:.6;n=normalize(n+(tw<2.?.10:-.10)*normalize(vec3(.3,1.,.5)));coat=1.;}
 if(M==14){float h=.45+.55*vn(w*3.);glow=vec3(1.9,.26,.03)*h*(.5+.8*max(dot(n,v),0.));}
 if(M==12)coat=.7;
 r=clamp(r,.04,1.);float F=pow(1.-max(dot(n,v),0.),5.);vec3 F0=mix(vec3(.04),b,A.z),S=F0+(max(vec3(1.-r),F0)-F0)*F;float env2=room(reflect(-v,n),r);
 float a2=r*r*r*r,nh=max(dot(n,normalize(K+v)),0.),D=a2/(3.14159*pow(nh*nh*(a2-1.)+1.,2.)),spec=min(D*.25,9.)*nl*sh;
 vec3 amb=vec3(.50+.20*n.y)*mix(vec3(1.),vec3(.97,.985,1.03),.5+.5*n.y);
 vec3 c=b*(1.-A.z)*(amb+nl*sh*1.5)+S*(env2*(.55+.45*sh)+spec*1.4)+glow;if(coat>0.){float cf=.04+.96*F;c+=coat*cf*(room(reflect(-v,flatN),.06)*(.6+.4*sh)*1.6);}
 g2=vec4(c,1.);}`;
const FULL=`#version 300 es
void main(){gl_Position=vec4(vec2(gl_VertexID&1,gl_VertexID>>1)*4.-1.,0.,1.);}`;
const ROOM=`uniform mat4 iVP;uniform vec3 eye;uniform vec4 fl;uniform sampler2D G9;
vec4 backdrop(vec2 u){vec2 c=(u-vec2(.5,.47))*vec2(1.,.92);float r=length(c);vec3 b=mix(vec3(.957,.961,.965),vec3(.800,.814,.832),smoothstep(.08,.86,r));vec4 a=iVP*vec4(u*2.-1.,1.,1.);vec3 d=normalize(a.xyz/a.w-eye);float s=0.;if(d.y<-.01){vec3 p=eye+d*(fl.x-eye.y)/d.y;vec2 q=(p.xz-fl.yz)/fl.w*.5+.5;if(all(greaterThan(q,vec2(0.)))&&all(lessThan(q,vec2(1.))))s=texture(G9,q).r;s*=smoothstep(.0,.34,-d.y);s=s*s*(3.-2.*s)*.85;}return vec4(b,s);}`;
const AO=`#version 300 es
precision highp float;precision highp int;out vec4 o;uniform sampler2D G0;uniform vec2 F,O;
void main(){ivec2 g=ivec2(gl_FragCoord.xy/O*F);vec4 c=texelFetch(G0,g,0);if(c.w<=0.){o=vec4(1.);return;}ivec2 k=ivec2(gl_FragCoord.xy)&3;float j=float((k.x*5+k.y*7+(k.x^k.y)*3)&15)/16.,a=0.,r=.13/c.w*F.y*1.7;
 for(int i=0;i<20;i++){float t=(float(i)+j)*2.39996,q=sqrt((float(i)+.5)/20.)*r;ivec2 p=clamp(g+ivec2(vec2(cos(t),sin(t))*q),ivec2(0),ivec2(F)-1);float d=texelFetch(G0,p,0).w;if(d>0.){float z=c.w-d;a+=smoothstep(.005,.05,z)*(1.-smoothstep(.12,.42,z));}}o=vec4(1.-a/20.);}`;
const RAMPS=`
vec3 heat(float s){
 vec3 c0=vec3(.19,.30,.46),c1=vec3(.27,.53,.71),c2=vec3(.93,.67,.20),c3=vec3(.93,.36,.09),c4=vec3(.86,.09,.14),c5=vec3(1.,.66,.16),c6=vec3(1.,.96,.86);
 if(s<.25)return mix(c0,c1,s/.25);
 if(s<.46)return mix(c1,c2,(s-.25)/.21);
 if(s<.65)return mix(c2,c3,(s-.46)/.19);
 if(s<.84)return mix(c3,c4,(s-.65)/.19);
 if(s<.96)return mix(c4,c5,(s-.84)/.12);
 return mix(c5,c6,clamp((s-.96)/.12,0.,1.));
}
vec3 qual(float q){
 vec3 g=vec3(.114,.620,.424),y=vec3(.910,.604,.110),r=vec3(.863,.180,.180);
 return q<.5?mix(g,y,smoothstep(.08,.50,q)):mix(y,r,smoothstep(.50,.85,q));
}`;
const CELL=`#version 300 es
precision highp float;precision highp int;out vec4 o;uniform sampler2D G0,G1,A0;uniform vec2 N,F;uniform float px;uniform int look;uniform vec3 vd,mp[96];uniform float ms[16];
${NOISE}
${ROOM}
${RAMPS}
void main(){ivec2 c=ivec2(gl_FragCoord.x,N.y-gl_FragCoord.y);vec2 uv=gl_FragCoord.xy/N;float B[16]=float[16](0.,8.,2.,10.,12.,4.,14.,6.,3.,11.,1.,9.,15.,7.,13.,5.);float th=(B[(c.y%4)*4+c.x%4]+.5)/16.,z=hash(c*ivec2(7,13)+ivec2(1,3))-.5;
 ivec2 g=ivec2(uv*F);int q=max(int(px),2);float cov=0.,lum=0.,st=0.;vec4 b0=vec4(0.),b1=vec4(0.);
 for(int i=0;i<4;i++){ivec2 p=g+ivec2(i%2,i/2)*q/2-q/4;vec4 s=texelFetch(G1,p,0);if(s.a>0.){lum+=s.r;st+=s.g;cov+=1.;b1=s;b0=texelFetch(G0,p,0);}}
 if(cov<2.){vec4 r=backdrop(uv);float s=floor(r.a*9.+th)/9.;o=vec4(mix(r.rgb,vec3(.40,.43,.47),s*.62),0.);return;}
 lum/=cov;st/=cov;float ao=texture(A0,uv).r;lum=pow(clamp(lum*1.16*mix(.40,1.,ao*ao),0.,1.),.72);
 if(look==1){float v=.62+.38*ao*(.5+.5*lum);v=.62+.38*floor((v-.62)/.38*3.+th)/3.;o=vec4(mix(vec3(.70,.74,.79),vec3(.985,.988,.99),clamp(v*1.6-.62,0.,1.)),1.);return;}
 if(look==2){if(st>.005){float sv=max(0.,st-.01),glw=smoothstep(.65,1.05,sv),qs=floor(clamp(sv,0.,1.08)*8.+th)/8.,sh=mix(.56+.48*floor(lum*4.+th)/4.,1.16,glw*.75);o=vec4(clamp(heat(qs)*sh+z*.04,0.,1.),1.);}else{float v=floor((.30+.62*lum)*6.+th)/6.;o=vec4(mix(vec3(.20,.23,.28),vec3(.90,.915,.93),clamp(v,0.,1.))+z*.03,1.);}return;}
 if(look==3){float qq=floor(clamp(st,0.,1.)*6.+th)/6.,sh=.56+.48*floor(lum*4.+th)/4.;o=vec4(clamp(qual(qq)*sh+z*.035,0.,1.),1.);return;}
 int mi=int(b1.a+.5)-1;float sc=ms[mi],T=th,v=lum;
 if(sc==1.){T=mix(th,hash(c+ivec2(41,3)),.8);v*=.88+.24*vn(vec2(c)*.35);}
 else if(sc==2.){float R[5]=float[5](.1,.5,.9,.7,.3);T=mix(R[c.y%5],hash(ivec2(c.x/7,c.y)),.45);}
 else if(sc==3.){int tw=(c.x/2+c.y/2)&3;v=min(v,.72)*(tw<2?1.1:.78)+.03;}
 else if(sc==4.){vec2 d=(vec2(c%4)+.5)/4.*6.2832;T=clamp(.5+.24*(cos(d.x)+cos(d.y)),.03,.97);}
 if(mi==6)v=clamp(v*.46+.86*pow(1.-abs(dot(b0.xyz,vd)),.9),0.,1.);if(mi==14)v=clamp(.08+v*.62+.30*vn(vec2(c)*.03),0.,1.);
 o=vec4(clamp(mp[mi*6+int(clamp(floor(v*5.+T),0.,5.))]+z*.055,0.,1.),1.);}`;
const LAST=`#version 300 es
precision highp float;precision highp int;out vec4 o;uniform sampler2D C0,G0,G1,G2,H0,H1,A0;uniform vec2 F,N,O;uniform float ss,gh,tx,pick,bare;uniform int look;
${NOISE}
${ROOM}
${RAMPS}
float edge(sampler2D a,sampler2D b,ivec2 p,int w,float nd){vec4 c=texelFetch(a,p,0),i=texelFetch(b,p,0);float e=0.;for(int k=0;k<2;k++){ivec2 d=k==0?ivec2(w,0):ivec2(0,w);vec4 n=texelFetch(a,p+d,0),m=texelFetch(a,p-d,0),j=texelFetch(b,p+d,0);if((i.a>0.)!=(j.a>0.)){e=1.;continue;}if(i.a==0.)continue;if(abs(i.b-j.b)>.5)e=1.;if(dot(c.xyz,n.xyz)<nd)e=max(e,.8);if(m.w>0.&&abs(n.w+m.w-2.*c.w)>.006*c.w)e=1.;}return e;}
vec3 film(vec3 x){return pow(clamp(x*(2.51*x+.03)/(x*(2.43*x+.59)+.14),0.,1.),vec3(1./2.2));}
void main(){vec2 u=gl_FragCoord.xy/O;ivec2 c=ivec2(u*N);vec3 col;int s=int(ss);ivec2 b=ivec2(gl_FragCoord.xy)*s;
 if(hash(c+ivec2(9,4))<tx)col=texelFetch(C0,c,0).rgb;
 else{float ao=0.;vec2 t=.5/vec2(textureSize(A0,0));for(int i=0;i<4;i++)ao+=texture(A0,u+t*(vec2(i%2,i/2)*4.-2.)).r*.25;vec4 r=backdrop(u);vec3 back=mix(r.rgb,vec3(.36,.39,.43),r.a*.62)+(hash(ivec2(gl_FragCoord.xy))-.5)/255.;vec3 a=vec3(0.);
  for(int i=0;i<s*s;i++){ivec2 p=b+ivec2(i%s,i/s);vec4 g=texelFetch(G1,p,0);if(g.a<=0.){a+=back;continue;}
   if(look==1)a+=mix(vec3(.74,.775,.82),vec3(.99,.992,.995),clamp(.30+.75*ao*(.45+.55*g.r),0.,1.));
   else if(look==2){if(g.g>.005){float sv=max(0.,g.g-.01),glw=smoothstep(.65,1.05,sv);a+=clamp(heat(sv)*mix((.58+.48*g.r)*mix(.62,1.,ao),1.18,glw*.75),0.,1.);}else a+=mix(vec3(.26,.29,.34),vec3(.92,.93,.945),clamp(.18+.85*g.r,0.,1.))*mix(.45,1.,ao);}
   else if(look==3)a+=qual(g.g)*(.56+.52*g.r)*mix(.65,1.,ao);
   else a+=film(texelFetch(G2,p,0).rgb*mix(.10,1.,ao*ao)*.74);}
  col=a/(ss*ss);}
 float ln=0.,gl=0.,gf=0.,pk=0.;for(int i=0;i<s*s;i++){ivec2 p=b+ivec2(i%s,i/s);if(look==1||look==3)ln+=edge(G0,G1,p,s,look==3?.992:.88);if(gh>0.){gl+=edge(H0,H1,p,s,.88);if(texelFetch(H1,p,0).a>0.)gf+=1.;}if(pick>0.){float q=texelFetch(G1,p,0).b;bool in0=abs(q-pick)<.5;for(int k=0;k<4;k++){ivec2 d=k==0?ivec2(2,0):k==1?ivec2(-2,0):k==2?ivec2(0,2):ivec2(0,-2);if((abs(texelFetch(G1,p+d*s,0).b-pick)<.5)!=in0){pk+=1.;break;}}}}
 float n=ss*ss;bool front=texelFetch(G1,b,0).a>0.;col=mix(col,look==3?vec3(.07,.12,.16):vec3(.10,.14,.21),clamp(ln/n,0.,1.)*(look==3?.76:.92));if(gh>0.){col=mix(col,front?vec3(.88,.91,.95):vec3(.82,.86,.91),(gf/n)*gh*(front?.18:.32));col=mix(col,vec3(.22,.29,.39),clamp(gl/n,0.,1.)*gh*(front?.40:.95));}col=mix(col,vec3(1.,.29,.07),clamp(pk/n,0.,1.));o=vec4(col,1.);if(bare>0.)o*=texelFetch(C0,c,0).a;}`;
const MARK=`#version 300 es
precision highp float;out vec4 o;void main(){o=vec4(1.);}`,BLUR=`#version 300 es
precision highp float;out vec4 o;uniform sampler2D T;uniform vec2 d;void main(){vec2 u=gl_FragCoord.xy/256.;float a=0.,w=0.;for(int i=-24;i<=24;i++){float g=exp(-float(i*i)/220.);a+=g*texture(T,u+d*float(i)/256.).r;w+=g;}o=vec4(a/w);}`;
