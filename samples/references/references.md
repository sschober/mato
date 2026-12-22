# Mato

>>(\{mato_dark_blue}m)

## Introduction /intro/

%In the following we describe, the motivation,
architecture and implementation of `mato`.
`mato` is a set of tools to transform markdown
formatted text into pdf files. It sets the pages
itself.

### Motivation /moti/

%Here in this section, we present the motivation
for creating `mato`. Please see [later](#arch)

#### Rendering performance

A prior version of `mato` used LaTeX as a backend, or
rendering engine, and a later one groff. Setting the
pages itself made `mato` quicker than both: a page
takes a few milliseconds.

#### Installation size

In addition to that, modern LaTeX distributions, like
TeX-Live, can easily take up above 1GB of disk space
and be very unwieldy to handle. `mato` is one program
and its fonts.

### Structure

The structure of this document is as follows: first,
we present the architecture of the chosen solution.
Then we detail the implentational approach we chose.

## Architecture /arch/

In the [previous section *](#intro), we presented the
motivation, why we created `mato`.

## Implementation /impl/

## Conclusion
