// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Package lawvereco is a minimal, high-performance library for finite categories.
//
// Design principles:
//   - Objects and morphisms are uint32 IDs (no pointers → nothing for the GC to scan).
//   - A finished Category occupies exactly ONE allocation ([]uint32, struct of arrays),
//     as do Functor and NatTrans.
//   - Composition: open addressing with linear probing, O(1), allocation-free.
//   - Identities are handled implicitly and never stored.
//
// Convention: Compose(g, f) = g ∘ f ("first f, then g"), requires Dst(f) == Src(g).
package lawvereco

import (
	"errors"
	"fmt"
	"math/bits"
	"slices"
	"sort"
)

type (
	Obj = uint32
	Mor = uint32
)

const (
	empty   = ^uint32(0)
	hashMul = 0x9E3779B97F4A7C15
)

var (
	ErrOutOfRange = errors.New("lawvereco: id out of range")
	ErrMismatch   = errors.New("lawvereco: mismatched categories/functors/lengths")
)

// LawError describes a violation of category, functor or naturality laws.
type LawError struct {
	Kind    string
	G, F, H uint32
}

func (e *LawError) Error() string {
	return fmt.Sprintf("lawvereco: %s (g=%d f=%d h=%d)", e.Kind, e.G, e.F, e.H)
}

func lawErr(kind string, g, f, h uint32) error { return &LawError{kind, g, f, h} }

// ───────────────────────────── Category ─────────────────────────────

// Category is an immutable finite category.
//
// Layout of buf: [src; m][dst; m][ident; n][perm; m][table; 3·cap]
type Category struct {
	n, m  uint32
	shift uint32 // 64 - log2(cap)
	mask  uint32
	tbase uint32
	buf   []uint32
}

func fromParts(n uint32, src, dst, ident []uint32, comps [][3]uint32) (*Category, error) {
	m := uint32(len(src))
	if len(dst) != int(m) || len(ident) != int(n) || uint64(len(src)) >= uint64(empty) {
		return nil, ErrMismatch
	}
	for i := range src {
		if src[i] >= n || dst[i] >= n {
			return nil, ErrOutOfRange
		}
	}
	for a, i := range ident {
		if i >= m || src[i] != uint32(a) || dst[i] != uint32(a) {
			return nil, lawErr("bad identity", 0, uint32(a), 0)
		}
	}
	need := max(len(comps), 1) * 2
	b := uint32(bits.Len(uint(need - 1)))
	if b < 1 {
		b = 1
	}
	capa := uint32(1) << b
	tbase := 3*m + n
	buf := make([]uint32, tbase+3*capa)
	copy(buf, src)
	copy(buf[m:], dst)
	copy(buf[2*m:], ident)
	perm := buf[2*m+n : 3*m+n]
	for i := range perm {
		perm[i] = uint32(i)
	}
	slices.SortFunc(perm, func(x, y uint32) int {
		if src[x] != src[y] {
			return cmpU(src[x], src[y])
		}
		if dst[x] != dst[y] {
			return cmpU(dst[x], dst[y])
		}
		return cmpU(x, y)
	})
	t := buf[tbase:]
	for i := range t {
		t[i] = empty
	}
	c := &Category{n: n, m: m, shift: 64 - b, mask: capa - 1, tbase: tbase, buf: buf}
	for _, e := range comps {
		if err := c.insert(e[0], e[1], e[2]); err != nil {
			return nil, err
		}
	}
	return c, nil
}

func cmpU(a, b uint32) int {
	switch {
	case a < b:
		return -1
	case a > b:
		return 1
	}
	return 0
}

func (c *Category) slot(g, f Mor) uint32 {
	k := uint64(g)<<32 | uint64(f)
	return uint32((k * hashMul) >> c.shift)
}

func (c *Category) insert(g, f, h Mor) error {
	if g >= c.m || f >= c.m || h >= c.m {
		return ErrOutOfRange
	}
	if c.Dst(f) != c.Src(g) {
		return lawErr("not composable", g, f, h)
	}
	if c.Src(h) != c.Src(f) || c.Dst(h) != c.Dst(g) {
		return lawErr("bad composite type", g, f, h)
	}
	if c.IsID(f) || c.IsID(g) {
		want := f
		if c.IsID(f) {
			want = g
		}
		if h != want {
			return lawErr("conflict", g, f, h)
		}
		return nil
	}
	t := c.buf[c.tbase:]
	for i := c.slot(g, f); ; i = (i + 1) & c.mask {
		e := t[3*i : 3*i+3 : 3*i+3]
		if e[0] == empty {
			e[0], e[1], e[2] = g, f, h
			return nil
		}
		if e[0] == g && e[1] == f {
			if e[2] != h {
				return lawErr("conflict", g, f, h)
			}
			return nil
		}
	}
}

func (c *Category) Objects() uint32   { return c.n }
func (c *Category) Morphisms() uint32 { return c.m }
func (c *Category) Src(f Mor) Obj     { return c.buf[f] }
func (c *Category) Dst(f Mor) Obj     { return c.buf[c.m+f] }
func (c *Category) ID(a Obj) Mor      { return c.buf[2*c.m+a] }
func (c *Category) IsID(f Mor) bool   { return c.ID(c.Src(f)) == f }
func (c *Category) perm() []Mor       { return c.buf[2*c.m+c.n : 3*c.m+c.n] }
func (c *Category) HeapBytes() int    { return cap(c.buf) * 4 }

// Compose returns g ∘ f; ok=false if not composable or not defined.
func (c *Category) Compose(g, f Mor) (Mor, bool) {
	if c.Dst(f) != c.Src(g) {
		return 0, false
	}
	if c.IsID(f) {
		return g, true
	}
	if c.IsID(g) {
		return f, true
	}
	t := c.buf[c.tbase:]
	for i := c.slot(g, f); ; i = (i + 1) & c.mask {
		e := t[3*i : 3*i+3 : 3*i+3]
		if e[0] == g && e[1] == f {
			return e[2], true
		}
		if e[0] == empty {
			return 0, false
		}
	}
}

// Hom returns Hom(a, b) as a sub-slice (no allocation; do not modify).
func (c *Category) Hom(a, b Obj) []Mor {
	p := c.perm()
	key := func(x Mor) uint64 { return uint64(c.Src(x))<<32 | uint64(c.Dst(x)) }
	k := uint64(a)<<32 | uint64(b)
	lo := sort.Search(len(p), func(i int) bool { return key(p[i]) >= k })
	hi := sort.Search(len(p), func(i int) bool { return key(p[i]) > k })
	return p[lo:hi]
}

// Out returns all morphisms with source a.
func (c *Category) Out(a Obj) []Mor {
	p := c.perm()
	lo := sort.Search(len(p), func(i int) bool { return c.Src(p[i]) >= a })
	hi := sort.Search(len(p), func(i int) bool { return c.Src(p[i]) > a })
	return p[lo:hi]
}

// Verify checks completeness of composition and associativity.
func (c *Category) Verify() error {
	for f := Mor(0); f < c.m; f++ {
		for _, g := range c.Out(c.Dst(f)) {
			gf, ok := c.Compose(g, f)
			if !ok {
				return lawErr("missing composite", g, f, 0)
			}
			for _, h := range c.Out(c.Dst(g)) {
				hg, ok1 := c.Compose(h, g)
				if !ok1 {
					return lawErr("missing composite", h, g, 0)
				}
				l, ok2 := c.Compose(hg, f)
				r, ok3 := c.Compose(h, gf)
				if !ok2 || !ok3 {
					return lawErr("missing composite", h, g, f)
				}
				if l != r {
					return lawErr("not associative", h, g, f)
				}
			}
		}
	}
	return nil
}

func (c *Category) composableTriples() [][3]uint32 {
	var v [][3]uint32
	for f := Mor(0); f < c.m; f++ {
		for _, g := range c.Out(c.Dst(f)) {
			if h, ok := c.Compose(g, f); ok {
				v = append(v, [3]uint32{g, f, h})
			}
		}
	}
	return v
}

// Op returns the opposite category Cᵒᵖ (same IDs, arrows reversed).
func (c *Category) Op() *Category {
	var comps [][3]uint32
	t := c.buf[c.tbase:]
	for i := 0; i+2 < len(t); i += 3 {
		if t[i] != empty {
			comps = append(comps, [3]uint32{t[i+1], t[i], t[i+2]})
		}
	}
	m := c.m
	r, err := fromParts(c.n, c.buf[m:2*m], c.buf[:m], c.buf[2*m:2*m+c.n], comps)
	if err != nil {
		panic(err)
	}
	return r
}

// Product returns C × D.
// Encoding: object (a,b) = a·|Ob D| + b, morphism (f,g) = f·|Mor D| + g.
func Product(c, d *Category) *Category {
	nd, md := d.n, d.m
	n, m := c.n*nd, c.m*md
	src := make([]uint32, 0, m)
	dst := make([]uint32, 0, m)
	for f := Mor(0); f < c.m; f++ {
		for g := Mor(0); g < md; g++ {
			src = append(src, c.Src(f)*nd+d.Src(g))
			dst = append(dst, c.Dst(f)*nd+d.Dst(g))
		}
	}
	ident := make([]uint32, 0, n)
	for a := Obj(0); a < c.n; a++ {
		for b := Obj(0); b < nd; b++ {
			ident = append(ident, c.ID(a)*md+d.ID(b))
		}
	}
	pc, pd := c.composableTriples(), d.composableTriples()
	comps := make([][3]uint32, 0, len(pc)*len(pd))
	for _, x := range pc {
		for _, y := range pd {
			if (c.IsID(x[1]) && d.IsID(y[1])) || (c.IsID(x[0]) && d.IsID(y[0])) {
				continue
			}
			comps = append(comps, [3]uint32{x[0]*md + y[0], x[1]*md + y[1], x[2]*md + y[2]})
		}
	}
	r, err := fromParts(n, src, dst, ident, comps)
	if err != nil {
		panic(err)
	}
	return r
}

// ───────────────────────────── Builder ─────────────────────────────

// Builder builds a Category. Every object automatically gets its identity.
type Builder struct {
	n        uint32
	src, dst []uint32
	ident    []uint32
	comps    [][3]uint32
}

func NewBuilder(objects, morphisms, compositions int) *Builder {
	return &Builder{
		src:   make([]uint32, 0, objects+morphisms),
		dst:   make([]uint32, 0, objects+morphisms),
		ident: make([]uint32, 0, objects),
		comps: make([][3]uint32, 0, compositions),
	}
}

func (b *Builder) Object() Obj {
	a := b.n
	b.n++
	b.ident = append(b.ident, uint32(len(b.src)))
	b.src = append(b.src, a)
	b.dst = append(b.dst, a)
	return a
}

func (b *Builder) Morphism(src, dst Obj) Mor {
	b.src = append(b.src, src)
	b.dst = append(b.dst, dst)
	return Mor(len(b.src) - 1)
}

// Compose records g ∘ f = h.
func (b *Builder) Compose(g, f, h Mor) *Builder {
	b.comps = append(b.comps, [3]uint32{g, f, h})
	return b
}

func (b *Builder) ID(a Obj) Mor { return b.ident[a] }

func (b *Builder) Build() (*Category, error) {
	return fromParts(b.n, b.src, b.dst, b.ident, b.comps)
}

// ───────────────────────────── Functor ─────────────────────────────

// Functor F: C → D. Memory: one allocation [obj; |Ob C|][mor; |Mor C|].
type Functor struct {
	Source, Target *Category
	m              []uint32
}

// NewFunctor creates and verifies a functor.
func NewFunctor(c, d *Category, obj []Obj, mor []Mor) (*Functor, error) {
	if len(obj) != int(c.n) || len(mor) != int(c.m) {
		return nil, ErrMismatch
	}
	m := make([]uint32, 0, len(obj)+len(mor))
	for _, o := range obj {
		if o >= d.n {
			return nil, ErrOutOfRange
		}
		m = append(m, o)
	}
	for _, f := range mor {
		if f >= d.m {
			return nil, ErrOutOfRange
		}
		m = append(m, f)
	}
	F := &Functor{c, d, m}
	if err := F.Verify(); err != nil {
		return nil, err
	}
	return F, nil
}

func IdentityFunctor(c *Category) *Functor {
	m := make([]uint32, 0, c.n+c.m)
	for a := uint32(0); a < c.n; a++ {
		m = append(m, a)
	}
	for f := uint32(0); f < c.m; f++ {
		m = append(m, f)
	}
	return &Functor{c, c, m}
}

// ComposeFunctors returns G ∘ F.
func ComposeFunctors(G, F *Functor) (*Functor, error) {
	if F.Target != G.Source {
		return nil, ErrMismatch
	}
	n := F.Source.n
	m := make([]uint32, len(F.m))
	for i, x := range F.m {
		if uint32(i) < n {
			m[i] = G.Obj(x)
		} else {
			m[i] = G.Mor(x)
		}
	}
	return &Functor{F.Source, G.Target, m}, nil
}

func (F *Functor) Obj(a Obj) Obj { return F.m[a] }
func (F *Functor) Mor(f Mor) Mor { return F.m[F.Source.n+f] }

func (F *Functor) Verify() error {
	c, d := F.Source, F.Target
	for f := Mor(0); f < c.m; f++ {
		ff := F.Mor(f)
		if d.Src(ff) != F.Obj(c.Src(f)) || d.Dst(ff) != F.Obj(c.Dst(f)) {
			return lawErr("functor type", 0, f, 0)
		}
	}
	for a := Obj(0); a < c.n; a++ {
		if F.Mor(c.ID(a)) != d.ID(F.Obj(a)) {
			return lawErr("functor identity", 0, a, 0)
		}
	}
	for f := Mor(0); f < c.m; f++ {
		for _, g := range c.Out(c.Dst(f)) {
			if h, ok := c.Compose(g, f); ok {
				if r, ok := d.Compose(F.Mor(g), F.Mor(f)); !ok || r != F.Mor(h) {
					return lawErr("functor composition", g, f, h)
				}
			}
		}
	}
	return nil
}

// ───────────────────────── Natural transformation ─────────────────────────

// NatTrans α: F ⇒ G (F, G: C → D).
type NatTrans struct {
	Source, Target *Functor
	comp           []Mor
}

// NewNatTrans creates and verifies α with components α_a.
func NewNatTrans(F, G *Functor, components []Mor) (*NatTrans, error) {
	if F.Source != G.Source || F.Target != G.Target || len(components) != int(F.Source.n) {
		return nil, ErrMismatch
	}
	for _, x := range components {
		if x >= F.Target.m {
			return nil, ErrOutOfRange
		}
	}
	t := &NatTrans{F, G, slices.Clone(components)}
	if err := t.Verify(); err != nil {
		return nil, err
	}
	return t, nil
}

func IdentityNat(F *Functor) *NatTrans {
	comp := make([]Mor, F.Source.n)
	for a := range comp {
		comp[a] = F.Target.ID(F.Obj(Obj(a)))
	}
	return &NatTrans{F, F, comp}
}

// Vertical returns β · α (α: F ⇒ G, β: G ⇒ H).
func Vertical(beta, alpha *NatTrans) (*NatTrans, error) {
	if alpha.Target != beta.Source {
		return nil, ErrMismatch
	}
	d := alpha.Source.Target
	comp := make([]Mor, len(alpha.comp))
	for i := range comp {
		h, ok := d.Compose(beta.comp[i], alpha.comp[i])
		if !ok {
			return nil, lawErr("missing composite", beta.comp[i], alpha.comp[i], 0)
		}
		comp[i] = h
	}
	return &NatTrans{alpha.Source, beta.Target, comp}, nil
}

func (t *NatTrans) At(a Obj) Mor { return t.comp[a] }

func (t *NatTrans) Verify() error {
	F, G := t.Source, t.Target
	c, d := F.Source, F.Target
	for a := Obj(0); a < c.n; a++ {
		x := t.At(a)
		if d.Src(x) != F.Obj(a) || d.Dst(x) != G.Obj(a) {
			return lawErr("component type", 0, a, 0)
		}
	}
	for f := Mor(0); f < c.m; f++ {
		l, ok1 := d.Compose(G.Mor(f), t.At(c.Src(f)))
		r, ok2 := d.Compose(t.At(c.Dst(f)), F.Mor(f))
		if !ok1 || !ok2 || l != r {
			return lawErr("naturality", 0, f, 0)
		}
	}
	return nil
}
