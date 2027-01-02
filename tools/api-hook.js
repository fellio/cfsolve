(function(){
  try{
    var W = (typeof window !== 'undefined') ? window : (typeof self !== 'undefined' ? self : globalThis);
    var hostLog = (typeof globalThis.__hostLog === 'function') ? globalThis.__hostLog : null;
    var origLog = (W.console && W.console.log) ? W.console.log.bind(W.console) : function(){};
    var counts = {};
    var MAX = 240;
    function emit(rec){
      try{
        var s = JSON.stringify(rec);
        if(hostLog) hostLog('__CFAPI__' + s);
        else origLog('__CFAPI__' + s);
      }catch(e){}
    }
    function cap(name){ counts[name] = (counts[name] || 0) + 1; return counts[name] <= MAX; }
    function hashStr(s){
      try{
        s = String(s);
        var h = 2166136261 >>> 0;
        for(var i=0;i<s.length;i++){ h ^= s.charCodeAt(i); h = Math.imul(h, 16777619) >>> 0; }
        return ('00000000' + h.toString(16)).slice(-8) + ':' + s.length;
      }catch(e){ return 'err'; }
    }
    function hashBytes(b){
      try{
        var h = 2166136261 >>> 0;
        for(var i=0;i<b.length;i++){ h ^= b[i]; h = Math.imul(h, 16777619) >>> 0; }
        return ('00000000' + h.toString(16)).slice(-8) + ':' + b.length;
      }catch(e){ return 'err'; }
    }
    function safe(v, depth, limit){
      try{
        if(v === undefined) return '<undefined>';
        if(v === null || typeof v === 'number' || typeof v === 'boolean') return v;
        if(typeof v === 'string') return v.length > limit ? v.slice(0, limit) + '...<len ' + v.length + '>' : v;
        if(typeof v === 'function') return '<function ' + (v.name || '') + '>';
        if(typeof v === 'symbol') return String(v);
        if(depth <= 0) return '<' + (v.constructor && v.constructor.name || typeof v) + '>';
        if(Array.isArray(v)) return v.slice(0, 64).map(function(x){ return safe(x, depth-1, limit); });
        if(typeof v.length === 'number' && typeof v.byteLength === 'number'){
          var b = new Uint8Array(v.buffer || v, v.byteOffset || 0, Math.min(v.byteLength || v.length, 1000000));
          return '<bytes ' + b.length + ' ' + hashBytes(b) + '>';
        }
        var o = {};
        var keys = Object.keys(v).slice(0, 32);
        for(var i=0;i<keys.length;i++){ o[keys[i]] = safe(v[keys[i]], depth-1, limit); }
        return o;
      }catch(e){ return '<err ' + String(e) + '>'; }
    }
    function wrap(obj, name, label, onCall, onResult, maxCap){
      try{
        if(!obj || typeof obj[name] !== 'function') return;
        var orig = obj[name];
        if(orig.__cfApiWrapped) return;
        var wrapped = function(){
          var self = this, args = Array.prototype.slice.call(arguments);
          var idx = 0;
          try{
            var n = counts[label + ':call'] || 0;
            counts[label + ':call'] = n + 1;
            idx = n + 1;
            if(idx <= (maxCap || MAX) && onCall) emit({api:label, phase:'call', n:idx, args:safe(onCall(self, args), 3, 2000)});
          }catch(e){}
          var res;
          try{ res = orig.apply(self, args); }
          catch(err){
            try{ if(idx <= (maxCap || MAX)) emit({api:label, phase:'throw', n:idx, err:String(err && err.message || err)}); }catch(e){}
            throw err;
          }
          try{
            if(res && typeof res.then === 'function'){
              res.then(function(v){
                try{ if(idx <= (maxCap || MAX) && onResult) emit({api:label, phase:'resolve', n:idx, ret:safe(onResult(self, args, v), 4, 30000)}); }catch(e){}
              }, function(err){
                try{ if(idx <= (maxCap || MAX)) emit({api:label, phase:'reject', n:idx, err:String(err && err.message || err)}); }catch(e){}
              });
            } else {
              if(idx <= (maxCap || MAX) && onResult) emit({api:label, phase:'ret', n:idx, ret:safe(onResult(self, args, res), 4, 30000)});
            }
          }catch(e){}
          return res;
        };
        wrapped.__cfApiWrapped = true;
        try{ Object.defineProperty(wrapped, 'length', {value: orig.length}); }catch(e){}
        obj[name] = wrapped;
      }catch(e){}
    }
    function wrapGet(proto, name, label, onCall, onResult, maxCap){
      try{
        if(!proto) return;
        var d = Object.getOwnPropertyDescriptor(proto, name);
        if(!d || !d.get || !d.configurable) return;
        var g = d.get;
        Object.defineProperty(proto, name, {
          configurable: true, enumerable: d.enumerable,
          get: function(){
            var self = this;
            var v = g.call(self);
            try{
              var n = counts[label + ':call'] || 0; counts[label + ':call'] = n + 1;
              if(n + 1 <= (maxCap || MAX) && onResult) emit({api:label, phase:'get', n:n+1, ret:safe(onResult(self, [], v), 4, 30000)});
            }catch(e){}
            return v;
          }
        });
      }catch(e){}
    }
    var E = W.Element && W.Element.prototype;
    var C = W.CanvasRenderingContext2D && W.CanvasRenderingContext2D.prototype;
    var O = W.OffscreenCanvasRenderingContext2D && W.OffscreenCanvasRenderingContext2D.prototype;
    function canvasTextResult(self, args, r){
      if(!r) return r;
      var o = {width:r.width};
      try{
        ['actualBoundingBoxLeft','actualBoundingBoxRight','actualBoundingBoxAscent','actualBoundingBoxDescent','fontBoundingBoxAscent','fontBoundingBoxDescent','emHeightAscent','emHeightDescent','hangingBaseline','alphabeticBaseline','ideographicBaseline'].forEach(function(k){
          if(r[k] !== undefined) o[k] = r[k];
        });
      }catch(e){}
      return o;
    }
    function wrapCanvasText(proto, tag){
      wrap(proto, 'measureText', tag + '.measureText',
        function(self, args){ return {font:String(self.font), text:String(args[0])}; },
        function(self, args, r){ return {font:String(self.font), text:String(args[0]), metrics:canvasTextResult(self,args,r)}; }, 300);
      wrap(proto, 'fillText', tag + '.fillText',
        function(self, args){ return {font:String(self.font), text:String(args[0]), x:args[1], y:args[2], maxWidth:args[3]}; },
        function(){ return null; }, 80);
      wrap(proto, 'getImageData', tag + '.getImageData',
        function(self, args){ return {x:args[0],y:args[1],w:args[2],h:args[3],opts:safe(args[4],2,500)}; },
        function(self, args, r){ return r && r.data ? {len:r.data.length, hash:hashBytes(r.data)} : r; }, 80);
    }
    wrapCanvasText(C, 'ctx');
    wrapCanvasText(O, 'octx');
    if(W.HTMLCanvasElement && W.HTMLCanvasElement.prototype){
      wrap(W.HTMLCanvasElement.prototype, 'getContext', 'canvas.getContext',
        function(self, args){ return {type:args[0], attrs:safe(args[1],2,500), w:self.width, h:self.height}; },
        function(self, args, r){ return r ? {ctor:(r.constructor && r.constructor.name) || '', attrs:(r.getContextAttributes ? safe(r.getContextAttributes(),2,500) : null)} : null; }, 40);
      wrap(W.HTMLCanvasElement.prototype, 'toDataURL', 'canvas.toDataURL',
        function(self, args){ return {type:args[0], quality:args[1], w:self.width, h:self.height}; },
        function(self, args, r){ return {len:String(r).length, hash:hashStr(r)}; }, 20);
    }
    if(W.SVGTextContentElement && W.SVGTextContentElement.prototype){
      wrap(W.SVGTextContentElement.prototype, 'getComputedTextLength', 'svg.getComputedTextLength',
        function(self, args){ return {text:String(self.textContent)}; },
        function(self, args, r){ return r; }, 120);
      wrap(W.SVGTextContentElement.prototype, 'getExtentOfChar', 'svg.getExtentOfChar',
        function(self, args){ return {text:String(self.textContent), index:args[0]}; },
        function(self, args, r){ return r ? {x:r.x,y:r.y,width:r.width,height:r.height} : r; }, 120);
    }
    if(W.SVGGraphicsElement && W.SVGGraphicsElement.prototype){
      wrap(W.SVGGraphicsElement.prototype, 'getBBox', 'svg.getBBox',
        function(self, args){ return {tag:self.tagName, text:String(self.textContent).slice(0,200)}; },
        function(self, args, r){ return r ? {x:r.x,y:r.y,width:r.width,height:r.height} : r; }, 80);
    }
    if(W.FontFaceSet && W.FontFaceSet.prototype){
      wrap(W.FontFaceSet.prototype, 'check', 'fonts.check',
        function(self, args){ return {font:String(args[0]), text:String(args[1])}; },
        function(self, args, r){ return r; }, 80);
    }
    if(W.Navigator && W.Navigator.prototype){
      wrap(W.Navigator.prototype, 'getBattery', 'nav.getBattery',
        function(){ return {}; },
        function(self, args, b){ return b ? {charging:b.charging, chargingTime:b.chargingTime, dischargingTime:b.dischargingTime, level:b.level} : b; }, 10);
      wrap(W.Navigator.prototype, 'getGamepads', 'nav.getGamepads',
        function(){ return {}; }, function(self,args,r){ return r ? r.length : r; }, 10);
    }
    try{
      if(W.NavigatorUAData && W.NavigatorUAData.prototype){
        wrap(W.NavigatorUAData.prototype, 'getHighEntropyValues', 'uadata.getHighEntropyValues',
          function(self, args){ return safe(args[0],2,500); },
          function(self, args, r){ return r; }, 10);
      }
    }catch(e){}
    if(W.Summarizer){
      wrap(W.Summarizer, 'availability', 'Summarizer.availability',
        function(self, args){ return safe(args,2,500); },
        function(self, args, r){ return r; }, 10);
      wrap(W.Summarizer, 'create', 'Summarizer.create',
        function(self, args){ return safe(args,2,500); },
        function(self, args, r){ return r ? '<object>' : r; }, 10);
    }
    if(W.OfflineAudioContext){
      var OAC = W.OfflineAudioContext.prototype;
      wrap(OAC, 'startRendering', 'offline.startRendering',
        function(self, args){ return {length:self.length, sampleRate:self.sampleRate}; },
        function(self, args, buf){
          if(!buf) return buf;
          try{
            var ch = [];
            for(var i=0;i<Math.min(buf.numberOfChannels, 4);i++){
              var d = buf.getChannelData(i);
              var b = new Uint8Array(d.buffer, d.byteOffset, Math.min(d.byteLength, 1000000));
              ch.push({len:d.length, hash:hashBytes(b)});
            }
            return {length:buf.length, sampleRate:buf.sampleRate, channels:buf.numberOfChannels, ch:ch};
          }catch(e){ return {length:buf.length, sampleRate:buf.sampleRate, channels:buf.numberOfChannels, err:String(e)}; }
        }, 20);
    }
    if(W.RTCPeerConnection){
      var RPC = W.RTCPeerConnection.prototype;
      wrap(RPC, 'createOffer', 'rtc.createOffer',
        function(self, args){ return {args:safe(args,3,2000), signalingState:self.signalingState, iceGatheringState:self.iceGatheringState}; },
        function(self, args, d){ return d ? {type:d.type, sdpLen:(d.sdp||'').length, sdp:d.sdp} : d; }, 10);
      wrap(RPC, 'createAnswer', 'rtc.createAnswer',
        function(self, args){ return {args:safe(args,3,2000)}; },
        function(self, args, d){ return d ? {type:d.type, sdpLen:(d.sdp||'').length, sdp:d.sdp} : d; }, 10);
      wrap(RPC, 'createDataChannel', 'rtc.createDataChannel',
        function(self, args){ return safe(args,2,500); }, function(self,args,r){ return r ? {label:r.label,id:r.id} : r; }, 10);
    }
    function wrapGL(Ctor, tag){
      if(!Ctor || !Ctor.prototype) return;
      var P = Ctor.prototype;
      wrap(P, 'getParameter', tag + '.getParameter',
        function(self, args){ return {p:args[0]}; },
        function(self, args, r){
          if(r && typeof r === 'object'){
            try{
              if(typeof r.length === 'number' && r.length <= 8) return Array.prototype.slice.call(r);
            }catch(e){}
            return '<obj ' + (r.constructor && r.constructor.name || '') + '>';
          }
          return r;
        }, 120);
      wrap(P, 'getExtension', tag + '.getExtension',
        function(self, args){ return {name:String(args[0])}; },
        function(self, args, r){ return r ? {ok:true, ctor:(r.constructor && r.constructor.name)||''} : null; }, 120);
      wrap(P, 'getShaderPrecisionFormat', tag + '.getShaderPrecisionFormat',
        function(self, args){ return {a:args[0], b:args[1]}; },
        function(self, args, r){ return r ? {rangeMin:r.rangeMin, rangeMax:r.rangeMax, precision:r.precision} : r; }, 80);
      wrap(P, 'getSupportedExtensions', tag + '.getSupportedExtensions',
        function(){ return {}; }, function(self,args,r){ return r ? r.slice(0) : r; }, 10);
    }
    wrapGL(W.WebGLRenderingContext, 'gl1');
    wrapGL(W.WebGL2RenderingContext, 'gl2');
    try{
      if(W.RTCPeerConnection){
        var origRPC = W.RTCPeerConnection;
        W.RTCPeerConnection = new Proxy(origRPC, {
          construct: function(target, args, newTarget){
            try{
              var n = counts['rtc.ctor'] = (counts['rtc.ctor']||0)+1;
              if(n <= 10) emit({api:'rtc.ctor', phase:'call', n:n, args:safe(args,3,2000)});
            }catch(e){}
            return Reflect.construct(target, args, newTarget);
          }
        });
        try{ W.RTCPeerConnection.prototype = origRPC.prototype; }catch(e){}
      }
    }catch(e){}
    setTimeout(function(){ try{ emit({api:'__summary__', phase:'counts', counts:counts}); }catch(e){} }, 8000);
  }catch(e){
    try{ console.log('__CFAPI_ERR__' + String(e)); }catch(_){}
  }
})();