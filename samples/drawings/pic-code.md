# Diagrams in markdown
>>(p)

A code block of type `pikchr` (or `pic`) is drawn with Pikchr, a
language in the spirit of pic, at the place of the code. This source

```
box "doc" "<md>";
arrow;
ellipse "parser";
arrow;
box "AST";
```

comes out like this:

```pikchr
box "doc" "<md>";
arrow;
ellipse "parser";
arrow;
box "AST";
```

You can see two boxes and one ellipse, connected by arrows.
