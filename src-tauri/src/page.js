(function () {
  if (globalThis.__ce) return;
  var L = __ceLocators;
  var refs = new Map();
  var ids = new WeakMap();
  var next = 1;
  var MARK_ID = "ce-extract-picker";
  const passwordNodes = new WeakSet();
  function isPasswordNode(node) {
    if (!node || node.tagName !== "INPUT") return false;
    const style = L.styleOf(node);
    if (node.type === "password" || /current-password|new-password/i.test(node.autocomplete)
        || (style && style.webkitTextSecurity && style.webkitTextSecurity !== "none")) {
      passwordNodes.add(node);
    }
    return passwordNodes.has(node);
  }

  function refOf(el) {
    var id = ids.get(el);
    if (!id) {
      id = next++;
      ids.set(el, id);
      refs.set(id, new WeakRef(el));
    }
    return id;
  }

  function el(id) {
    var held = refs.get(Number(id));
    var found = held && held.deref();
    if (!found || !found.isConnected) {
      throw new Error("Element " + id + " is no longer on the page. Take a new snapshot.");
    }
    return found;
  }

  /** Offset of a same-origin frame's viewport inside the top viewport. */
  function frameOffset(node) {
    var x = 0;
    var y = 0;
    var view = node.ownerDocument && node.ownerDocument.defaultView;
    while (view && view.frameElement) {
      var frame = view.frameElement;
      var rect = frame.getBoundingClientRect();
      var style = L.styleOf(frame);
      x += rect.left + (style ? parseFloat(style.borderLeftWidth) + parseFloat(style.paddingLeft) : 0);
      y += rect.top + (style ? parseFloat(style.borderTopWidth) + parseFloat(style.paddingTop) : 0);
      view = view.parent;
    }
    return { x: x, y: y };
  }

  function topRect(node) {
    var rect = node.getBoundingClientRect();
    var offset = frameOffset(node);
    return { x: rect.left + offset.x, y: rect.top + offset.y, width: rect.width, height: rect.height };
  }

  function targetOf(node) {
    if (node.tagName === "INPUT" && node.labels && node.labels.length) {
      var rect = node.getBoundingClientRect();
      if (rect.width < 2 || rect.height < 2 || !L.visible(node)) return node.labels[0];
    }
    return node;
  }

  function describeNode(node) {
    if (!node || !node.tagName) return "";
    return L.roleOf(node) + " \"" + L.clip(L.nameOf(node), 60) + "\"";
  }

  /** Scrolls the element into view and returns the point to click in top-viewport CSS pixels. */
  function point(id) {
    var node = targetOf(el(id));
    node.scrollIntoView({ block: "center", inline: "center", behavior: "instant" });
    var rect = node.getBoundingClientRect();
    var offset = frameOffset(node);
    var cx = rect.left + rect.width / 2;
    var cy = rect.top + rect.height / 2;
    var root = node.getRootNode();
    var hit = root.elementFromPoint ? root.elementFromPoint(cx, cy) : node.ownerDocument.elementFromPoint(cx, cy);
    var ok = !!hit && (hit === node || node.contains(hit) || hit.contains(node));
    return {
      x: offset.x + cx,
      y: offset.y + cy,
      width: rect.width,
      height: rect.height,
      ok: ok,
      cover: ok ? "" : describeNode(hit)
    };
  }

  function selectContents(id) {
    var node = el(id);
    node.focus();
    if (typeof node.select === "function") {
      node.select();
      return true;
    }
    if (node.isContentEditable) {
      var range = node.ownerDocument.createRange();
      range.selectNodeContents(node);
      var selection = node.ownerDocument.defaultView.getSelection();
      selection.removeAllRanges();
      selection.addRange(range);
      return true;
    }
    return false;
  }

  function focus(id) {
    var node = el(id);
    node.focus();
    return true;
  }

  function textOf(max, links) {
    max = max || 20000;
    var out = [];
    var size = 0;
    var BLOCK = /^(p|div|section|article|li|ul|ol|tr|table|h[1-6]|header|footer|main|nav|aside|br|dd|dt|blockquote|pre|form|fieldset)$/;
    function walk(node) {
      if (size > max) return;
      if (node.nodeType === 3) {
        var text = node.nodeValue.replace(/\s+/g, " ");
        if (text.trim()) { out.push(text); size += text.length; }
        return;
      }
      if (node.nodeType !== 1) return;
      var tag = node.tagName.toLowerCase();
      if (tag === "script" || tag === "style" || tag === "noscript" || tag === "svg" || node.id === MARK_ID) return;
      var style = L.styleOf(node);
      if (style && (style.display === "none" || style.visibility === "hidden")) return;
      var block = BLOCK.test(tag);
      if (block) out.push("\n");
      if (node.shadowRoot) walk(node.shadowRoot);
      var kids = node.childNodes;
      for (var i = 0; i < kids.length; i++) walk(kids[i]);
      if (links && tag === "a" && node.href && !/^javascript:/i.test(node.getAttribute("href") || "")) {
        out.push(" <" + node.href + ">");
      }
      if (tag === "img" && links && node.alt) out.push(" [image: " + L.clip(node.alt, 60) + "]");
      if (block) out.push("\n");
    }
    if (document.body) walk(document.body);
    var text = out.join("").replace(/[ \t]+\n/g, "\n").replace(/\n{3,}/g, "\n\n").trim();
    return text.length > max ? text.slice(0, max) + "\n\u2026" : text;
  }

  function idle() {
    return {
      ready: document.readyState,
      resources: performance.getEntriesByType("resource").length
    };
  }

  function rectOf(id) {
    var node = el(id);
    node.scrollIntoView({ block: "center", inline: "center", behavior: "instant" });
    return topRect(node);
  }

  function nextLink(text) {
    var words = text ? [String(text).toLowerCase()] : ["next", "next page", "\u203a", "\u00bb", ">", "more results", "load more", "show more"];
    var rel = L.queryAll("a[rel~=next], link[rel~=next]").filter(function (node) { return node.tagName === "A" && L.visible(node); });
    if (rel.length) return refOf(rel[0]);
    var all = L.queryAll("a, button, [role=button], [role=link]").filter(L.visible);
    for (var w = 0; w < words.length; w++) {
      for (var i = 0; i < all.length; i++) {
        var node = all[i];
        if (node.disabled || node.getAttribute("aria-disabled") === "true") continue;
        var name = L.nameOf(node).toLowerCase();
        var label = (node.getAttribute("aria-label") || "").toLowerCase();
        if (name === words[w] || label === words[w] || label.indexOf(words[w] + " page") === 0) return refOf(node);
      }
    }
    return null;
  }

  // Extraction

  function signature(node) {
    var classes = Array.prototype.filter.call(node.classList || [], function (name) {
      return /^[a-zA-Z_-][\w-]*$/.test(name) && !/\d{3,}/.test(name) && !/(active|selected|hover|focus|odd|even|first|last)/i.test(name);
    }).slice(0, 2);
    return node.tagName.toLowerCase() + classes.map(function (name) { return "." + (typeof CSS !== "undefined" && CSS.escape ? CSS.escape(name) : name); }).join("");
  }

  function siblingsLike(node) {
    var parent = node.parentElement;
    if (!parent) return [];
    var sig = signature(node);
    return Array.prototype.filter.call(parent.children, function (child) { return signature(child) === sig; });
  }

  function itemOf(node) {
    var current = node;
    var best = null;
    while (current && current.parentElement && current !== document.body) {
      var like = siblingsLike(current);
      if (like.length >= 3) { best = current; break; }
      current = current.parentElement;
    }
    return best || node;
  }

  function pathWithin(node, item) {
    if (node === item) return "";
    var parts = [];
    var current = node;
    while (current && current !== item) {
      var parent = current.parentElement;
      if (!parent) break;
      var tag = current.tagName.toLowerCase();
      var same = Array.prototype.filter.call(parent.children, function (child) { return child.tagName === current.tagName; });
      parts.unshift(same.length > 1 ? tag + ":nth-of-type(" + (same.indexOf(current) + 1) + ")" : tag);
      current = parent;
    }
    return ":scope > " + parts.join(" > ");
  }

  var PRICE = /([$\u20ac\u00a3\u00a5\u20b9]\s?\d[\d.,]*|\d[\d.,]*\s?(usd|eur|gbp|\u20ac))/i;

  function fieldsOf(item) {
    var fields = [];
    var used = {};
    function add(name, selector, attr) {
      var base = name;
      var n = 2;
      while (used[name]) name = base + n++;
      used[name] = true;
      fields.push({ name: name, selector: selector, attr: attr });
    }
    var heading = item.querySelector("h1, h2, h3, h4, h5, h6, [role=heading]");
    if (heading) add("title", pathWithin(heading, item), "text");
    var link = item.tagName === "A" ? item : item.querySelector("a[href]");
    if (link) {
      if (!heading) add("title", pathWithin(link, item), "text");
      add("link", pathWithin(link, item), "href");
    }
    var image = item.querySelector("img");
    if (image) add("image", pathWithin(image, item), "src");
    var walker = document.createTreeWalker(item, 1);
    var node = walker.nextNode();
    var texts = 0;
    while (node && fields.length < 10) {
      var own = Array.prototype.some.call(node.childNodes, function (child) { return child.nodeType === 3 && child.nodeValue.trim(); });
      if (own && node !== heading && (!heading || !heading.contains(node)) && (!link || node !== link) && L.visible(node)) {
        var text = L.clip(node.innerText || node.textContent, 200);
        if (text) {
          if (PRICE.test(text) && !used.price) add("price", pathWithin(node, item), "text");
          else if (texts < 5) { texts++; add("text", pathWithin(node, item), "text"); }
        }
      }
      node = walker.nextNode();
    }
    if (!fields.length) add("text", "", "text");
    return fields;
  }

  function valueOf(node, attr) {
    if (!node) return "";
    if (isPasswordNode(node)) {
      if (attr === "value" || attr === "data-value") return node.value ? "\u2022\u2022\u2022" : "";
      return "";
    }
    if (attr === "href") return node.href || node.getAttribute("href") || "";
    if (attr === "src") return node.currentSrc || node.src || node.getAttribute("src") || "";
    if (attr === "value") return node.value || "";
    if (attr && attr !== "text") return node.getAttribute(attr) || "";
    return L.clip(node.innerText || node.textContent || "", 500);
  }

  function extract(spec) {
    var items = L.queryAll(spec.item);
    var rows = [];
    for (var i = 0; i < items.length && rows.length < 2000; i++) {
      var row = {};
      var filled = false;
      for (var f = 0; f < spec.fields.length; f++) {
        var field = spec.fields[f];
        var node = null;
        try { node = field.selector ? items[i].querySelector(field.selector) : items[i]; } catch (e) { node = null; }
        var value = valueOf(node, field.attr);
        if (value) filled = true;
        row[field.name] = value;
      }
      if (filled) rows.push(row);
    }
    return rows;
  }

  function specFor(node) {
    var item = itemOf(node);
    var parent = item.parentElement;
    var selector = (parent ? L.cssPath(parent) + " > " : "") + signature(item);
    return { item: selector, fields: fieldsOf(item) };
  }

  var picking = null;
  function pick(timeoutMs) {
    if (picking) picking.cancel();
    return new Promise(function (resolve) {
      var layer = document.createElement("div");
      layer.id = MARK_ID;
      layer.style.cssText = "position:fixed;inset:0;pointer-events:none;z-index:2147483647;";
      var shadow = layer.attachShadow({ mode: "closed" });
      var box = document.createElement("div");
      box.style.cssText = "position:fixed;box-sizing:border-box;border:2px solid #0ea5e9;background:rgba(14,165,233,.12);border-radius:3px;display:none;";
      var group = document.createElement("div");
      var hint = document.createElement("div");
      hint.textContent = "Click an item in the list to extract. Esc cancels.";
      hint.style.cssText = "position:fixed;left:50%;top:12px;transform:translateX(-50%);background:#0f172a;color:#e2e8f0;font:13px Segoe UI,Arial,sans-serif;padding:6px 10px;border-radius:6px;box-shadow:0 2px 10px rgba(0,0,0,.4);";
      shadow.appendChild(group);
      shadow.appendChild(box);
      shadow.appendChild(hint);
      (document.body || document.documentElement).appendChild(layer);
      var timer = setTimeout(function () { finish(null); }, timeoutMs || 120000);
      function outline(node) {
        var rect = node.getBoundingClientRect();
        box.style.display = "block";
        box.style.left = rect.left + "px";
        box.style.top = rect.top + "px";
        box.style.width = rect.width + "px";
        box.style.height = rect.height + "px";
        group.textContent = "";
        var like = siblingsLike(itemOf(node));
        for (var i = 0; i < like.length && i < 200; i++) {
          var r = like[i].getBoundingClientRect();
          var ghost = document.createElement("div");
          ghost.style.cssText = "position:fixed;box-sizing:border-box;border:1px dashed #f59e0b;left:" + r.left + "px;top:" + r.top + "px;width:" + r.width + "px;height:" + r.height + "px;";
          group.appendChild(ghost);
        }
      }
      function move(event) {
        var node = event.composedPath ? event.composedPath()[0] : event.target;
        if (node && node.nodeType === 1) outline(node);
      }
      function click(event) {
        event.preventDefault();
        event.stopPropagation();
        event.stopImmediatePropagation();
        var node = event.composedPath ? event.composedPath()[0] : event.target;
        if (!node || node.nodeType !== 1) return;
        var spec = specFor(node);
        finish({ spec: spec, preview: extract(spec).slice(0, 5) });
      }
      function key(event) {
        if (event.key === "Escape") {
          event.preventDefault();
          finish(null);
        }
      }
      function block(event) {
        event.preventDefault();
        event.stopPropagation();
      }
      function finish(result) {
        clearTimeout(timer);
        document.removeEventListener("mousemove", move, true);
        document.removeEventListener("click", click, true);
        document.removeEventListener("mousedown", block, true);
        document.removeEventListener("mouseup", block, true);
        document.removeEventListener("keydown", key, true);
        layer.remove();
        picking = null;
        resolve(result);
      }
      document.addEventListener("mousemove", move, true);
      document.addEventListener("click", click, true);
      document.addEventListener("mousedown", block, true);
      document.addEventListener("mouseup", block, true);
      document.addEventListener("keydown", key, true);
      picking = { cancel: function () { finish(null); } };
    });
  }

  function scrollBy(dx, dy) {
    var scroller = document.scrollingElement || document.documentElement;
    var before = scroller.scrollTop;
    window.scrollBy(dx, dy);
    return { moved: Math.abs(scroller.scrollTop - before) > 1, scrollY: scroller.scrollTop, scrollHeight: scroller.scrollHeight };
  }


  globalThis.__ce = {point, selectContents, focus, text: textOf, idle, rectOf, nextLink, extract, pick, scrollBy};
})();
