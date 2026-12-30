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

(function(){
  try {
    function logSvg(kind, el, value) {
      try {
        var info = { kind: kind, value: value, text: el && el.textContent, style: el && el.getAttribute && el.getAttribute('style'), cls: el && el.getAttribute && el.getAttribute('class'), x: el && el.getAttribute && el.getAttribute('x'), y: el && el.getAttribute && el.getAttribute('y'), idx: el && el.parentNode ? Array.prototype.indexOf.call(el.parentNode.children, el) : -1, count: el && el.parentNode ? el.parentNode.children.length : -1 };
        console.log('DIGESTOUT SVGANS ' + JSON.stringify(info));
      } catch(e) { console.log('DIGESTOUT SVGANS err ' + String(e)); }
    }
    if (typeof SVGGraphicsElement !== 'undefined' && SVGGraphicsElement.prototype.getBBox) {
      var gb = SVGGraphicsElement.prototype.getBBox;
      SVGGraphicsElement.prototype.getBBox = function() {
        var r = gb.apply(this, arguments);
        logSvg('getBBox', this, { x: r.x, y: r.y, width: r.width, height: r.height });
        return r;
      };
    }
    if (typeof SVGTextContentElement !== 'undefined') {
      ['getComputedTextLength','getSubStringLength','getExtentOfChar','getStartPositionOfChar','getEndPositionOfChar','getRotationOfChar','getNumberOfChars','getCharNumAtPosition'].forEach(function(name){
        var orig = SVGTextContentElement.prototype[name];
        if (!orig) return;
        SVGTextContentElement.prototype[name] = function() {
          var r = orig.apply(this, arguments);
          var v = r;
          if (r && typeof r === 'object' && 'width' in r) v = { x: r.x, y: r.y, width: r.width, height: r.height };
          logSvg(name, this, v);
          return r;
        };
      });
    }
  } catch(e) { try { console.log('DIGESTOUT SVGANS setup err ' + String(e)); } catch(_) {} }
})();
