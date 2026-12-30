(function(){
  try {
    var orig = crypto.subtle.digest.bind(crypto.subtle);
    function hex(buf) { var u=new Uint8Array(buf), s=''; for (var i=0;i<u.length;i++) s+=(u[i]<16?'0':'')+u[i].toString(16); return s; }
    crypto.subtle.digest = function(algo, data) {
      var len = 0, head = '';
      try {
        len = data && data.byteLength;
        var u = data ? new Uint8Array(data.buffer || data, data.byteOffset||0, Math.min(80,len||0)) : null;
        head = u ? String.fromCharCode.apply(null, u).replace(/[^\x20-\x7e]/g,'.') : '';
      } catch(e) {}
      var p = orig(algo, data);
      if (p && p.then) return p.then(function(buf){ try { console.log('DIGESTOUT', 'len='+len, 'hash='+hex(buf), 'head='+head); } catch(e) {} return buf; });
      return p;
    };
  } catch(e) { try { console.log('DIGESTOUT setup err', String(e)); } catch(_) {} }
})();
