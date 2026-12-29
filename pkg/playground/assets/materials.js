const rgb=h=>[1,3,5].map(i=>parseInt(h.slice(i,i+2),16)/255),clamp=(x,a=0,b=1)=>Math.min(b,Math.max(a,x)),mix=(a,b,t)=>a+(b-a)*t;
const HOT=['#4a0d02','#b32405','#ff4a12','#ffa03a','#fff0cf'],CYCLE=3;
const MATERIALS=[
 ['Steel','#08090c #2a2f38 #69727f #aab3bf #e3e8ee #ffffff','.60 .60 .61',.17,1,.84,0],
 ['Aluminium','#101216 #474d56 #8e959e #c6cbd1 #eef0f2 #ffffff','.88 .89 .90',.27,1,.94,0],
 ['Cast iron','#060607 #1b1c1f #37393e #5a5d64 #8b8f97 #c9ccd1','.17 .17 .18',.55,.6,.62,1],
 ['Brass','#140900 #54300a #a8690f #e7ab2c #ffe08a #fffbe6','.90 .60 .20',.18,1,.84,0],
 ['Copper','#140402 #521708 #a8401c #e6814d #ffc4a0 #fff3ea','.93 .52 .36',.20,1,.84,0],
 ['Titanium','#0b0a0d #2f2c34 #645e68 #9b949c #d2cbcf #f7f3f3','.50 .47 .44',.33,1,.76,2],
 ['Blued titanium','#0a0618 #2b1a78 #2f57d8 #3fb0c9 #e0b252 #fff1cf','.45 .45 .60',.24,1,.86,0],
 ['Gold','#1a0d00 #6b3d00 #c98500 #ffc21f #ffe98f #fffdf0','1. .66 .18',.12,1,.90,0],
 ['Blue anodised','#02061a #08206f #1446e0 #4c8bff #b0d2ff #f4f9ff','.03 .13 .72',.28,.9,.74,0],
 ['Orange anodised','#1a0502 #6a1604 #e03c07 #ff7a2a #ffc294 #fff4ea','1. .27 .03',.28,.9,.74,0],
 ['Carbon fibre','#030304 #0d0e11 #1f2126 #3e424b #858b97 #eceff4','.035 .036 .04',.16,.75,.62,3],
 ['Rubber','#040405 #0e0e10 #1c1c1f #2f2f33 #4c4c52 #7d7d85','.022 .022 .024',.85,0,.62,4],
 ['Ceramic','#3b3a41 #8a8790 #c9c5c6 #ebe8e4 #faf8f4 #ffffff','.80 .78 .74',.38,0,.80,4],
 ['Chrome','#000000 #10131a #3d4a60 #9fb0c8 #f0f6ff #ffffff','.80 .81 .84',.05,1,.98,0],
 ['Red-hot Inconel','#1c0200 #5e0900 #c41a00 #ff5208 #ffb340 #fff6cf','.30 .10 .05',.42,.5,.92,1],
 ['Green anodised','#00120c #00402c #0a8f62 #3fd79b #bdf7da #f3fff9','.02 .42 .20',.28,.9,.74,0]].map(([name,p,tone,rough,metal,albedo,screen])=>({name,pal:p.split(' '),tone:tone.split(' ').map(Number),rough,metal,albedo,screen}));
const MADE_OF={w16:[[/^piston/,1],[/^pin/,13],[/^rod/,5],[/^s(in|out)\d/,8],[/^(vin|vout)/,7],[/_cam_/,0],[/^turbo.*rotor/,13],[/^turbo/,14],[/^exhaust$/,6],[/^(crank|damper|flywheel)/,0],[/^pipes/,1],[/^belts/,11],[/./,2]],
 gearbox:[[/wheel\.rim/,3],[/pinion|worm\.shaft/,13],[/out\.gear/,0],[/hub/,2],[/brg|ring/,7],[/cover|cart/,8],[/shim|gasket/,4],[/bolt|nut|clip|tab/,0],[/lip/,11],[/shaft/,5],[/./,1]],
 delta:[[/^(arm|platform)/,9],[/^(cheek|motor)/,2],[/^rods/,10],[/^(balls|ends|pin|foot|shaft)/,13],[/^gripper/,11],[/^(tops|feet|high|low|bearings)/,0],[/./,1]]};
const SHELL={w16:/^(block|head|deck|pipes|belts|plugs|guides|exhaust$|turbo)/,gearbox:/^(?!worm|mid|out)/},STRESSED={w16:/^(?!piston|pin|rod|crank|damper|flywheel)/};
const SEEN={w16:{aim:[-.27,.095,0],reach:.40,yaw:.80,pitch:.30,floor:-.15},gearbox:{aim:[.15,.03,.08],reach:.42,yaw:1.05,pitch:.32,floor:-.303},delta:{aim:[0,-.58,0],reach:.90,yaw:.95,pitch:.16,floor:-1.32}};
const ARC_MAT=[
 [/anodiz\w*[_ -]?orange|orange[_ -]?anodiz|al_7075_anodized_orange|(?:^|[^a-z])orange(?:$|[^a-z])/,9],
 [/anodiz\w*[_ -]?blue|blue[_ -]?anodiz|(?:^|[^a-z])blue(?:$|[^a-z])/,8],
 [/anodiz\w*[_ -]?green|green[_ -]?anodiz|(?:^|[^a-z])(green|pcb)(?:$|[^a-z])/,15],
 [/heat[_ -]?tint|blued/,6],
 [/inconel|(?:^|[^a-z])hot(?:$|[^a-z])/,14],
 [/carbon|cfrp/,10],
 [/chrome|stainless|304|316/,13],
 [/black[_ -]?oxide/,0],
 [/gx15|cast[_ -]?iron|fc200|gg20|gg25|ggg40|enjl|pa12|mjf|nylon/,2],
 [/cusn|bronze|brass/,3],
 [/copper/,4],
 [/ti[_ -]?6al[_ -]?4v|ti64|titanium/,5],
 [/gold/,7],
 [/nbr|rubber|viton|tpu|epdm|silicone|fkm|elastomer/,11],
 [/ceramic|fr4/,12],
 [/c45|s45c|42crmo4|100cr6|40cr|s355|a36|1045|4140|(?:^|[^a-z])ct\d|steel/,0],
 [/alum|6061|7075|(?:^|[^a-z])al(?:$|[^a-z])/,1]];
function mapArcMaterial(name,pbr){
 const k=(name||'').trim().toLowerCase();
 if(k){
  const exact=MATERIALS.findIndex(a=>a.name.toLowerCase()==k);
  if(exact>=0)return exact;
  const hit=ARC_MAT.find(a=>a[0].test(k));
  if(hit)return hit[1];
 }
 if(pbr){
  const bc=pbr.baseColorFactor||[.6,.6,.6],mt=pbr.metallicFactor??.5,rg=pbr.roughnessFactor??.4;
  let best=0,far=1e9;
  for(let i=0;i<MATERIALS.length;i++){
   if(i==14)continue;
   const a=MATERIALS[i],d=(a.tone[0]-bc[0])**2+(a.tone[1]-bc[1])**2+(a.tone[2]-bc[2])**2+.6*(a.metal-mt)**2+.4*(a.rough-rg)**2;
   if(d<far){far=d;best=i}
  }
  return best;
 }
 return 0;
}
