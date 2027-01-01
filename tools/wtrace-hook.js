(function(){
  try{
    var root=(typeof window!=='undefined')?window:(typeof self!=='undefined'?self:null);
    if(!root) return;
    if(root.__cfhook_installed) return;
    root.__cfhook_installed=true;
    var nativeSlice=Array.prototype.slice;
    var nativeStringify=JSON.stringify;
    var inHook=false;
    var logs=0, counts={}, arrSeq=1, arrInfo=new WeakMap();
    function emit(rec){ if(inHook) return; if(logs>=2500) return; var k=rec.kind||'x'; if(counts[k]===undefined) counts[k]=0; if(k==='arrpush' && counts[k]>=400) return; if(k==='pairtrue' && counts[k]>=120) return; if(k==='pairfalse' && counts[k]>=30) return; if(k==='arrresult' && counts[k]>=150) return; if(k.indexOf('canvas.')===0 && counts[k]>=150) return; if(k==='fromCharCode' && counts[k]>=120) return; if(k==='arrresult2' && counts[k]>=300) return; if(k==='arrpush2' && counts[k]>=150) return; if(counts[k]>=250) return; counts[k]++; logs++; try{ rec.rid=rid; rec.t=Math.round((root.performance&&root.performance.now)?root.performance.now():Date.now()); console.log('__CFHOOK__'+nativeStringify(rec)); }catch(e){} }
    var rid=Math.floor(Math.random()*1e6);
    function stack(n){ try{ return String(new Error().stack||'').split('\n').slice(2,2+(n||6)).join(' <- ').slice(0,700); }catch(e){ return ''; } }
    function inCandNum(v){ return typeof v==='number' && ((v>=128&&v<=143)||(v>=1536&&v<=1551)||(v>=1648&&v<=1663)||(v>=1744&&v<=1759)||(v>=1952&&v<=1967)||(v>=2064&&v<=2079)); }
    function candCount(s){ if(typeof s!=='string') return 0; var n=0; for(var i=0;i<s.length;i++){ var c=s.charCodeAt(i); if((c>=128&&c<=143)||(c>=1536&&c<=2079)) n++; } return n; }
    function interesting(s){ if(typeof s!=='string') return false; if(candCount(s)>0) return true; if(/&#x?[0-9a-fA-F]+;/.test(s)) return true; if(/\\[0-9a-fA-F]{2,6}/.test(s)) return true; if(/U\+[0-9a-fA-F]{2,}/.test(s)) return true; return false; }
    function head(s,n){ try{ s=String(s); return s.slice(0,n||80); }catch(e){ return ''; } }
    try{ var sfc=String.fromCharCode; String.fromCharCode=function(){ var a=nativeSlice.call(arguments); var r=sfc.apply(String,arguments); try{ var hit=false; for(var i=0;i<a.length;i++){ if(inCandNum(a[i])){ hit=true; break; } } if(hit) emit({kind:'fromCharCode',n:a.length,args:a.slice(0,24),retLen:r.length,retCand:candCount(r),st:stack(6)}); }catch(e){} return r; }; }catch(e){}
    try{ var sfcp=String.fromCodePoint; String.fromCodePoint=function(){ var a=nativeSlice.call(arguments); var r=sfcp.apply(String,arguments); try{ var hit=false; for(var i=0;i<a.length;i++){ if(inCandNum(a[i])){ hit=true; break; } } if(hit||a.length>1) emit({kind:'fromCodePoint',n:a.length,args:a.slice(0,24),retLen:r.length,retCand:candCount(r),st:stack(6)}); }catch(e){} return r; }; }catch(e){}
    try{ var td=root.TextDecoder&&TextDecoder.prototype.decode; if(td){ TextDecoder.prototype.decode=function(){ var r=td.apply(this,arguments); try{ if(candCount(r)>0) emit({kind:'TextDecoder',len:r.length,cand:candCount(r),head:head(r,80),st:stack(6)}); }catch(e){} return r; }; } }catch(e){}
    try{ var dcp=root.decodeURIComponent; if(dcp){ root.decodeURIComponent=function(){ var r=dcp.apply(this,arguments); try{ if(candCount(r)>0) emit({kind:'decodeURIComponent',len:r.length,cand:candCount(r),head:head(r,80),st:stack(6)}); }catch(e){} return r; }; } }catch(e){}
    function wrapCanvas(P,label){
      if(!P) return;
      ['measureText','fillText','strokeText'].forEach(function(n){
        try{ var d=Object.getOwnPropertyDescriptor(P,n); if(!d||typeof d.value!=='function'||!d.configurable) return; var o=d.value; var w=function(a){ var args=nativeSlice.call(a); var r=o.apply(this,args); try{ emit({kind:'canvas.'+label+'.'+n,font:this&&this.font,text:head(args[0],80),len:String(args[0]||'').length,cand:candCount(String(args[0]||'')),width:r&&r.width,st:stack(5)}); }catch(e){} return r; }; Object.defineProperty(P,n,{value:w,writable:true,configurable:true,enumerable:d.enumerable}); }catch(e){}
      });
      try{ var gi=P.getImageData; if(typeof gi==='function'){ P.getImageData=function(){ var a=nativeSlice.call(arguments); var r=gi.apply(this,arguments); try{ emit({kind:'canvas.'+label+'.getImageData',args:a.slice(0,6).map(function(x){return typeof x==='object'?JSON.stringify(x):x;}),len:r&&r.data&&r.data.length}); }catch(e){} return r; }; } }catch(e){}
    }
    wrapCanvas(root.CanvasRenderingContext2D&&CanvasRenderingContext2D.prototype,'2d');
    wrapCanvas(root.OffscreenCanvasRenderingContext2D&&OffscreenCanvasRenderingContext2D.prototype,'offscreen');
    try{ if(typeof root.FontFace==='function'){
      var FF=root.FontFace; var FFp=new Proxy(FF,{construct:function(t,args,nt){
        try{ var src=args[1]; var sd=''; if(typeof src==='string') sd=head(src,120); else if(src&&typeof src==='object'){ var u=null; try{ u=new Uint8Array(src.buffer||src,src.byteOffset||0,Math.min(24,src.byteLength||src.length||0)); }catch(e){} sd=Object.prototype.toString.call(src)+' len='+(src.byteLength||src.length)+' bytes='+(u?nativeSlice.call(u).join(','):''); } else sd=String(src); emit({kind:'FontFace.ctor',family:args[0],src:sd,desc:args[2]?JSON.stringify(args[2]).slice(0,200):'',st:stack(5)}); }catch(e){}
        var inst=Reflect.construct(t,args,nt);
        try{ if(inst&&inst.load){ var ol=inst.load; inst.load=function(){ var p=ol.apply(this,arguments); try{ p.then(function(f){ emit({kind:'FontFace.loadOK',family:f&&f.family,status:f&&f.status}); },function(e){ emit({kind:'FontFace.loadERR',family:args[0],err:String(e)}); }); }catch(e){} return p; }; } }catch(e){}
        return inst;
      }});
      root.FontFace=FFp;
    } }catch(e){}
    try{ var FS=root.FontFaceSet&&FontFaceSet.prototype; if(FS){ ['check','load','add'].forEach(function(n){ try{ var d=Object.getOwnPropertyDescriptor(FS,n); if(!d||typeof d.value!=='function'||!d.configurable) return; var o=d.value; var w=function(){ var a=nativeSlice.call(arguments); var r=o.apply(this,a); try{ emit({kind:'FontFaceSet.'+n,args:a.map(function(x){return typeof x==='string'?head(x,80):Object.prototype.toString.call(x);}),ret:(r&&r.then)?'promise':r,st:stack(5)}); }catch(e){} return r; }; Object.defineProperty(FS,n,{value:w,writable:true,configurable:true,enumerable:d.enumerable}); }catch(e){} }); } }catch(e){}
    ['getBBox','getComputedTextLength','getExtentOfChar','getSubStringLength','getNumberOfChars'].forEach(function(n){
      [root.SVGElement&&SVGElement.prototype,root.SVGGraphicsElement&&SVGGraphicsElement.prototype,root.SVGTextContentElement&&SVGTextContentElement.prototype].forEach(function(P){
        try{ if(!P) return; var d=Object.getOwnPropertyDescriptor(P,n); if(!d||typeof d.value!=='function'||!d.configurable) return; var o=d.value; var w=function(){ var a=nativeSlice.call(arguments); var r=o.apply(this,a); try{ var txt=''; try{txt=this.textContent||'';}catch(e){} var rv=(r&&typeof r==='object'&&r.width!==undefined)?{x:r.x,y:r.y,width:r.width,height:r.height}:r; emit({kind:'SVG.'+n,tag:this.tagName,text:head(txt,100),len:txt.length,cand:candCount(txt),args:a.map(function(x){return typeof x==='string'?head(x,40):x;}),ret:rv,st:stack(5)}); }catch(e){} return r; }; Object.defineProperty(P,n,{value:w,writable:true,configurable:true,enumerable:d.enumerable}); }catch(e){}
      });
    });
    function wrapSetter(P,name,kind){ try{ if(!P) return; var d=Object.getOwnPropertyDescriptor(P,name); if(!d||!d.set||!d.configurable) return; var s=d.set; Object.defineProperty(P,name,{configurable:true,enumerable:d.enumerable,get:d.get,set:function(v){ try{ if(interesting(v)) emit({kind:kind,val:head(v,160),len:String(v).length,cand:candCount(String(v)),st:stack(5)}); }catch(e){} return s.call(this,v); }}); }catch(e){} }
    wrapSetter(root.Element&&Element.prototype,'innerHTML','set.innerHTML');
    wrapSetter(root.Element&&Element.prototype,'outerHTML','set.outerHTML');
    wrapSetter(root.ShadowRoot&&ShadowRoot.prototype,'innerHTML','set.shadowInnerHTML');
    wrapSetter(root.Node&&Node.prototype,'textContent','set.textContent');
    wrapSetter(root.Node&&Node.prototype,'nodeValue','set.nodeValue');
    wrapSetter(root.CharacterData&&CharacterData.prototype,'data','set.data');
    try{ var ctn=Document.prototype.createTextNode; Document.prototype.createTextNode=function(v){ try{ if(interesting(v)) emit({kind:'createTextNode',val:head(v,160),len:String(v).length,cand:candCount(String(v)),st:stack(5)}); }catch(e){} return ctn.apply(this,arguments); }; }catch(e){}
    try{ var sa=Element.prototype.setAttribute; Element.prototype.setAttribute=function(n,v){ try{ if(interesting(v)) emit({kind:'setAttribute',name:String(n),val:head(v,160),cand:candCount(String(v)),st:stack(5)}); }catch(e){} return sa.apply(this,arguments); }; }catch(e){}
    try{ if(root.CSSStyleDeclaration){ var sp=CSSStyleDeclaration.prototype.setProperty; CSSStyleDeclaration.prototype.setProperty=function(n,v){ try{ if(interesting(v)) emit({kind:'CSS.setProperty',name:String(n),val:head(v,160),st:stack(5)}); }catch(e){} return sp.apply(this,arguments); }; } }catch(e){}
    try{ if(root.CSSStyleSheet){ ['insertRule','replaceSync'].forEach(function(n){ var o=CSSStyleSheet.prototype[n]; if(typeof o==='function'){ CSSStyleSheet.prototype[n]=function(){ try{ if(interesting(arguments[0])) emit({kind:'CSSSheet.'+n,val:head(arguments[0],160),st:stack(5)}); }catch(e){} return o.apply(this,arguments); }; } }); } }catch(e){}
    try{ if(root.DOMParser){ var pfs=DOMParser.prototype.parseFromString; DOMParser.prototype.parseFromString=function(h){ try{ if(interesting(h)) emit({kind:'DOMParser',val:head(h,160),len:String(h).length,cand:candCount(String(h)),st:stack(5)}); }catch(e){} return pfs.apply(this,arguments); }; } }catch(e){}
    try{ if(root.Range){ var ccf=Range.prototype.createContextualFragment; Range.prototype.createContextualFragment=function(h){ try{ if(interesting(h)) emit({kind:'createContextualFragment',val:head(h,160),st:stack(5)}); }catch(e){} return ccf.apply(this,arguments); }; } }catch(e){}
    try{ if(root.Document){ ['write','writeln'].forEach(function(n){ var o=Document.prototype[n]; if(typeof o==='function'){ Document.prototype[n]=function(){ try{ for(var i=0;i<arguments.length;i++){ if(interesting(arguments[i])) emit({kind:'doc.'+n,val:head(arguments[i],160),st:stack(5)}); } }catch(e){} return o.apply(this,arguments); }; } }); } }catch(e){}
    try{ var gbcr=Element.prototype.getBoundingClientRect; Element.prototype.getBoundingClientRect=function(){ var r=gbcr.apply(this,arguments); try{ var txt=''; try{txt=this.textContent||'';}catch(e){} var html=''; try{html=this.outerHTML||'';}catch(e){} if(candCount(txt)>0 || interesting(txt) || interesting(html)) emit({kind:'gBCR',tag:this.tagName,text:head(txt,100),html:head(html,120),ret:{x:r.x,y:r.y,w:r.width,h:r.height},st:stack(5)}); }catch(e){} return r; }; }catch(e){}
    ['offsetWidth','offsetHeight','scrollWidth','clientWidth'].forEach(function(n){ try{ var P=root.HTMLElement&&HTMLElement.prototype; if(!P) return; var d=Object.getOwnPropertyDescriptor(P,n); if(!d||!d.get||!d.configurable) return; var g=d.get; Object.defineProperty(P,n,{configurable:true,enumerable:d.enumerable,get:function(){ var v=g.call(this); try{ var txt=''; try{txt=this.textContent||'';}catch(e){} var html=''; try{html=this.innerHTML||'';}catch(e){} if(candCount(txt)>0||interesting(txt)||interesting(html)) emit({kind:'H.'+n,tag:this.tagName,text:head(txt,100),html:head(html,120),ret:v,st:stack(5)}); }catch(e){} return v; }}); }catch(e){} });
    function arrAllCand(a){ if(!a||!a.length) return false; for(var i=0;i<a.length;i++){ if(!inCandNum(a[i])) return false; } return true; }
    function isSmallInt(v){ return typeof v==='number' && Number.isInteger(v) && v>=0 && v<=4096; }
    function arrAllSmall(a){ if(!a||!a.length) return false; for(var i=0;i<a.length;i++){ if(!isSmallInt(a[i])) return false; } return true; }
    function arrBlockSpread(a){ var seen={}; var n=0; for(var i=0;i<a.length;i++){ var b=Math.floor(a[i]/16); if(!seen[b]){ seen[b]=1; n++; } } return n; }
    var pushSeen={}, pushSeenN=0;
    function arrMax(a){ var m=0; for(var i=0;i<a.length;i++){ if(a[i]>m) m=a[i]; } return m; }
    function logArrResult(tag,arr,stackN){ if(inHook) return; inHook=true; try{ if(!arr||!arr.length) return; var all=arrAllCand(arr); if(all && (arr.length===4 || arr.length===38 || arr.length===42 || arr.length===96 || arr.length>=4)){ emit({kind:'arrresult',tag:tag,len:arr.length,vals:nativeSlice.call(arr,0,60),st:stack(stackN||6)}); } else if(arr.length>=4 && arr.length<=300 && arrAllSmall(arr) && arrBlockSpread(arr)>=3 && arrMax(arr)>=128){ emit({kind:'arrresult2',tag:tag,len:arr.length,vals:nativeSlice.call(arr,0,200),st:stack(stackN||6)}); } }catch(e){} finally{ inHook=false; } }
    try{ var AP=root.Array&&root.Array.prototype; if(AP){
      var push=AP.push; var wp=function(){ var r=push.apply(this,arguments); if(inHook) return r; inHook=true; try{ var a=arguments;
        if(a.length>=2 && typeof a[0]==='number' && typeof a[1]==='boolean' && inCandNum(a[0])){
          var isTrue=a[1]===true; if(isTrue) emit({kind:'pairtrue',cp:a[0],args:nativeSlice.call(a,0,8),arrLen:this.length,st:stack(6)}); else if(counts.pairfalse===undefined||counts.pairfalse<30) emit({kind:'pairfalse',cp:a[0],args:nativeSlice.call(a,0,8),arrLen:this.length,st:stack(4)});
        }
        if(a.length===1 && inCandNum(a[0])){
          var info=arrInfo.get(this); if(!info){ info={id:arrSeq++,st:stack(6),firstT:Math.round(root.performance?root.performance.now():0)}; arrInfo.set(this,info); }
          if(this.length===4 || this.length===38 || this.length===42 || this.length===96 || this.length===130 || this.length===186){ emit({kind:'arrpush',id:info.id,len:this.length,last:a[0],vals:nativeSlice.call(this,0,50),st:stack(6)}); }
        }
        if(a.length===1 && isSmallInt(a[0]) && this.length>=8 && this.length<=200 && arrAllSmall(this) && arrBlockSpread(this)>=3 && arrMax(this)>=128){
          var st2=stack(8);
          if(!pushSeen[st2] && pushSeenN<200){ pushSeen[st2]=1; pushSeenN++; emit({kind:'arrpush2',len:this.length,vals:nativeSlice.call(this,0,200),st:st2}); }
        }
      }catch(e){} finally{ inHook=false; } return r; }; Object.defineProperty(AP,'push',{value:wp,writable:true,configurable:true,enumerable:false});
      ['filter','map','slice','concat'].forEach(function(n){ try{ var d=Object.getOwnPropertyDescriptor(AP,n); if(!d||typeof d.value!=='function'||!d.configurable) return; var o=d.value; var w=function(){ var r=o.apply(this,arguments); try{ logArrResult('Array.'+n,r,6); }catch(e){} return r; }; Object.defineProperty(AP,n,{value:w,writable:true,configurable:true,enumerable:d.enumerable}); }catch(e){} });
      try{ var dsort=Object.getOwnPropertyDescriptor(AP,'sort'); if(dsort&&typeof dsort.value==='function'&&dsort.configurable){ var osort=dsort.value; var wsort=function(){ if(inHook) return osort.apply(this,arguments); inHook=true; try{ if(this.length>=4&&this.length<=300&&arrAllSmall(this)&&arrBlockSpread(this)>=3&&arrMax(this)>=128) emit({kind:'arrsort',len:this.length,vals:nativeSlice.call(this,0,200),st:stack(8)}); }catch(e){} finally{ inHook=false; } return osort.apply(this,arguments); }; Object.defineProperty(AP,'sort',{value:wsort,writable:true,configurable:true,enumerable:dsort.enumerable}); } }catch(e){}
      try{ var AF=root.Array&&root.Array.from; if(typeof AF==='function'){ root.Array.from=function(){ var r=AF.apply(this,arguments); if(inHook) return r; inHook=true; try{ if(r&&r.length>=4&&r.length<=300&&arrAllSmall(r)&&arrBlockSpread(r)>=3&&arrMax(r)>=128) emit({kind:'arrfrom',len:r.length,vals:nativeSlice.call(r,0,200),st:stack(8)}); }catch(e){} finally{ inHook=false; } return r; }; } }catch(e){}
    } }catch(e){}
    try{ if(typeof root.Worker==='function'){ var W=root.Worker; root.Worker=new Proxy(W,{construct:function(t,args,nt){ try{ emit({kind:'new.Worker',url:head(args[0],140),opts:args[1]?JSON.stringify(args[1]):'',st:stack(5)}); }catch(e){} return Reflect.construct(t,args,nt); }}); } }catch(e){}
    try{ if(typeof root.Blob==='function'){ var B=root.Blob; root.Blob=new Proxy(B,{construct:function(t,args,nt){ try{ var parts=args[0]||[]; var total=0; var cand=0; for(var i=0;i<parts.length;i++){ var s=String(parts[i]); total+=s.length; cand+=candCount(s); } emit({kind:'new.Blob',parts:parts.length,total:total,cand:cand,type:args[1]&&args[1].type,st:stack(4)}); }catch(e){} return Reflect.construct(t,args,nt); }}); } }catch(e){}
    try{ if(root.Worker&&root.Worker.prototype&&root.Worker.prototype.postMessage){ var pm=root.Worker.prototype.postMessage; root.Worker.prototype.postMessage=function(msg){ try{ var s=typeof msg==='string'?msg:''; emit({kind:'worker.postMessage',len:s.length,cand:candCount(s),head:head(s,6000),st:stack(4)}); if(typeof msg==='string' && root.__CF_WORKER_EXTRA__ && msg.indexOf('__cfhook_installed')<0){ msg = root.__CF_WORKER_EXTRA__ + '\n' + msg; return pm.call(this,msg); } }catch(e){} return pm.apply(this,arguments); }; } }catch(e){}
    try{ if(root.DedicatedWorkerGlobalScope&&root.DedicatedWorkerGlobalScope.prototype&&root.DedicatedWorkerGlobalScope.prototype.postMessage){ var gpm=root.DedicatedWorkerGlobalScope.prototype.postMessage; root.DedicatedWorkerGlobalScope.prototype.postMessage=function(msg){ try{ var s=typeof msg==='string'?msg:''; emit({kind:'worker.postMessageOut',len:s.length,cand:candCount(s),head:head(s,80),st:stack(4)}); }catch(e){} return gpm.apply(this,arguments); }; } }catch(e){}
    try{ if(root.self&&root.self.eval){ var ev=root.self.eval; root.self.eval=function(code){ try{ emit({kind:'eval',len:String(code).length,cand:candCount(String(code)),head:head(code,80),st:stack(4)}); }catch(e){} return ev.apply(this,arguments); }; } }catch(e){}
    try{ if(root.JSON&&typeof root.JSON.stringify==='function'){ var jstr=root.JSON.stringify; root.JSON.stringify=function(){ var r=jstr.apply(this,arguments); if(inHook) return r; inHook=true; try{ var av=arguments[0]; if(Array.isArray(av)&&av.length>=4&&av.length<=300&&arrAllSmall(av)&&arrBlockSpread(av)>=3&&arrMax(av)>=128) emit({kind:'jsonarr',len:av.length,vals:nativeSlice.call(av,0,200),st:stack(8)}); }catch(e){} finally{ inHook=false; } return r; }; } }catch(e){}
  }catch(e){ try{ console.log('__CFHOOK__'+JSON.stringify({kind:'wtrace_err',err:String(e)})); }catch(_){} }
})();

(function(){
  try{
    var root=(typeof window!=='undefined')?window:(typeof self!=='undefined'?self:null);
    if(!root||!root.TextEncoder||!root.TextEncoder.prototype||!root.TextEncoder.prototype.encode) return;
    if(root.__cftele_installed) return; root.__cftele_installed=true;
    var oe=root.TextEncoder.prototype.encode;
    var seen={};
    root.TextEncoder.prototype.encode=function(s){
      try{
        if(typeof s==='string' && s.length>120 && (s.charAt(0)==='[' || s.length>500)){
          var key=s.length+'|'+s.slice(0,60);
          if(!seen[key]){
            seen[key]=1;
            try{ console.log('__CFHOOK__'+JSON.stringify({kind:'TELE',len:s.length,s:s})); }catch(e){}
          }
        }
      }catch(e){}
      return oe.apply(this,arguments);
    };
  }catch(e){}
})();
