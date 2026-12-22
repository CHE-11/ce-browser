var __ceLocators = (function () {
  function clip(text, max) {
    text = String(text == null ? "" : text).replace(/\s+/g, " ").trim();
    return text.length > max ? text.slice(0, max - 1) + "\u2026" : text;
  }

  function styleOf(el) {
    var view = (el.ownerDocument && el.ownerDocument.defaultView) || window;
    try { return view.getComputedStyle(el); } catch (e) { return null; }
  }

  function roleOf(el) {
    var explicit = el.getAttribute && el.getAttribute("role");
    if (explicit) return explicit.split(/\s+/)[0].toLowerCase();
    var tag = el.tagName ? el.tagName.toLowerCase() : "";
    if (tag === "a" && el.hasAttribute("href")) return "link";
    if (tag === "button" || tag === "summary") return "button";
    if (tag === "select") return el.multiple ? "listbox" : "combobox";
    if (tag === "textarea") return "textbox";
    if (tag === "option") return "option";
    if (tag === "img") return "img";
    if (/^h[1-6]$/.test(tag)) return "heading";
    if (tag === "input") {
      var type = (el.getAttribute("type") || "text").toLowerCase();
      if (type === "checkbox") return "checkbox";
      if (type === "radio") return "radio";
      if (type === "range") return "slider";
      if (type === "number") return "spinbutton";
      if (type === "search") return "searchbox";
      if (type === "button" || type === "submit" || type === "reset" || type === "image") return "button";
      if (type === "file") return "button";
      return "textbox";
    }
    if (el.isContentEditable) return "textbox";
    return tag;
  }

  function labelText(el) {
    var doc = el.ownerDocument;
    var by = el.getAttribute && el.getAttribute("aria-labelledby");
    if (by && doc) {
      var parts = by.split(/\s+/).map(function (id) {
        var node = doc.getElementById(id);
        return node ? node.textContent : "";
      });
      var joined = clip(parts.join(" "), 120);
      if (joined) return joined;
    }
    var aria = el.getAttribute && el.getAttribute("aria-label");
    if (aria && aria.trim()) return clip(aria, 120);
    if (el.labels && el.labels.length) {
      var label = clip(el.labels[0].innerText || el.labels[0].textContent, 120);
      if (label) return label;
    }
    return "";
  }

  function nameOf(el) {
    var label = labelText(el);
    if (label) return label;
    var tag = el.tagName ? el.tagName.toLowerCase() : "";
    if (tag === "img") return clip(el.getAttribute("alt") || el.getAttribute("title") || "", 120);
    if (tag === "input") {
      var type = (el.getAttribute("type") || "text").toLowerCase();
      if (type === "submit" || type === "button" || type === "reset") return clip(el.value || type, 120);
      if (type === "image") return clip(el.getAttribute("alt") || "image", 120);
      return clip(el.getAttribute("placeholder") || el.getAttribute("title") || el.getAttribute("name") || "", 120);
    }
    if (tag === "textarea" || tag === "select") {
      return clip(el.getAttribute("placeholder") || el.getAttribute("title") || el.getAttribute("name") || "", 120);
    }
    var text = clip(el.innerText || el.textContent || "", 120);
    if (text) return text;
    var title = el.getAttribute && el.getAttribute("title");
    if (title) return clip(title, 120);
    var img = el.querySelector && el.querySelector("img[alt]");
    if (img) return clip(img.getAttribute("alt"), 120);
    var svgTitle = el.querySelector && el.querySelector("svg title");
    if (svgTitle) return clip(svgTitle.textContent, 120);
    return "";
  }

  function visible(el) {
    if (!el || !el.getBoundingClientRect) return false;
    var rect = el.getBoundingClientRect();
    if (rect.width < 1 || rect.height < 1) return false;
    var style = styleOf(el);
    if (!style) return true;
    if (style.visibility === "hidden" || style.display === "none") return false;
    if (Number(style.opacity) === 0) return false;
    return true;
  }

  function cssEscape(value) {
    if (typeof CSS !== "undefined" && CSS.escape) return CSS.escape(value);
    return String(value).replace(/[^a-zA-Z0-9_-]/g, function (c) { return "\\" + c; });
  }

  function stableId(id) {
    return id && !/\d{3,}/.test(id) && !/^[0-9]/.test(id) && !/[:]/.test(id) && id.length < 60;
  }

  function cssPath(el) {
    var parts = [];
    var node = el;
    while (node && node.nodeType === 1 && parts.length < 12) {
      var tag = node.tagName.toLowerCase();
      if (node.id && stableId(node.id)) {
        parts.unshift("#" + cssEscape(node.id));
        break;
      }
      var parent = node.parentElement;
      if (!parent) {
        parts.unshift(tag);
        break;
      }
      var same = Array.prototype.filter.call(parent.children, function (child) { return child.tagName === node.tagName; });
      parts.unshift(same.length > 1 ? tag + ":nth-of-type(" + (same.indexOf(node) + 1) + ")" : tag);
      node = parent;
    }
    return parts.join(" > ");
  }

  function allRoots(doc) {
    var roots = [doc];
    var stack = [doc];
    while (stack.length) {
      var root = stack.pop();
      var walker = (root.ownerDocument || root).createTreeWalker(root, 1);
      var node = walker.currentNode;
      while (node) {
        if (node.shadowRoot) {
          roots.push(node.shadowRoot);
          stack.push(node.shadowRoot);
        }
        if (node.tagName === "IFRAME" || node.tagName === "FRAME") {
          try {
            var inner = node.contentDocument;
            if (inner && inner.documentElement) {
              roots.push(inner);
              stack.push(inner);
            }
          } catch (e) {}
        }
        node = walker.nextNode();
      }
    }
    return roots;
  }

  function queryAll(selector) {
    var found = [];
    var roots = allRoots(document);
    for (var i = 0; i < roots.length; i++) {
      try {
        var list = roots[i].querySelectorAll(selector);
        for (var j = 0; j < list.length; j++) found.push(list[j]);
      } catch (e) {}
    }
    return found;
  }

  return { clip, styleOf, roleOf, nameOf, visible, cssPath, queryAll };
})();
