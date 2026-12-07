// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package lawvereco

import "testing"

func cyclic(t testing.TB, k uint32) *Category {
	b := NewBuilder(1, int(k), int(k*k))
	o := b.Object()
	g := []Mor{b.ID(o)}
	for i := uint32(1); i < k; i++ {
		g = append(g, b.Morphism(o, o))
	}
	for i := uint32(0); i < k; i++ {
		for j := uint32(0); j < k; j++ {
			b.Compose(g[i], g[j], g[(i+j)%k])
		}
	}
	c, err := b.Build()
	if err != nil {
		t.Fatal(err)
	}
	return c
}

func arrow(t testing.TB) (*Category, Mor) {
	b := NewBuilder(2, 1, 0)
	x, y := b.Object(), b.Object()
	f := b.Morphism(x, y)
	c, err := b.Build()
	if err != nil {
		t.Fatal(err)
	}
	return c, f
}

func TestCategoryLaws(t *testing.T) {
	c := cyclic(t, 5)
	if err := c.Verify(); err != nil {
		t.Fatal(err)
	}
	if h, ok := c.Compose(2, 3); !ok || h != 0 {
		t.Fatal("g²∘g³ != e")
	}
	if len(c.Hom(0, 0)) != 5 {
		t.Fatal("hom size")
	}
	if err := c.Op().Verify(); err != nil {
		t.Fatal(err)
	}
}

func TestDetectsErrors(t *testing.T) {
	b := NewBuilder(1, 1, 2)
	x := b.Object()
	f := b.Morphism(x, x)
	c, _ := b.Build()
	if c.Verify() == nil {
		t.Fatal("missing f∘f not detected")
	}
	b.Compose(f, f, f).Compose(f, f, b.ID(x))
	if _, err := b.Build(); err == nil {
		t.Fatal("conflict not detected")
	}
}

func TestFunctorAndNat(t *testing.T) {
	z4, z2 := cyclic(t, 4), cyclic(t, 2)
	red, err := NewFunctor(z4, z2, []Obj{0}, []Mor{0, 1, 0, 1})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := NewFunctor(z4, z2, []Obj{0}, []Mor{0, 1, 1, 1}); err == nil {
		t.Fatal("bad functor accepted")
	}
	comp, err := ComposeFunctors(IdentityFunctor(z2), red)
	if err != nil || comp.Verify() != nil {
		t.Fatal("functor composition")
	}
	id4 := IdentityFunctor(z4)
	a, err := NewNatTrans(id4, id4, []Mor{1})
	if err != nil {
		t.Fatal(err)
	}
	b, err := Vertical(a, a)
	if err != nil || b.At(0) != 2 {
		t.Fatal("vertical")
	}
}

func TestProductAndNat(t *testing.T) {
	a, f := arrow(t)
	p := Product(a, a)
	if p.Objects() != 4 || p.Morphisms() != 9 {
		t.Fatal("product size")
	}
	if err := p.Verify(); err != nil {
		t.Fatal(err)
	}
	if h := p.Hom(0, 3); len(h) != 1 || h[0] != f*a.Morphisms()+f {
		t.Fatal("product hom")
	}
	b := NewBuilder(1, 0, 0)
	b.Object()
	one, _ := b.Build()
	fx, _ := NewFunctor(one, a, []Obj{0}, []Mor{a.ID(0)})
	fy, _ := NewFunctor(one, a, []Obj{1}, []Mor{a.ID(1)})
	if _, err := NewNatTrans(fx, fy, []Mor{f}); err != nil {
		t.Fatal(err)
	}
	if _, err := NewNatTrans(fy, fx, []Mor{f}); err == nil {
		t.Fatal("bad nat accepted")
	}
}

func BenchmarkCompose(b *testing.B) {
	c := cyclic(b, 256)
	b.ReportAllocs()
	b.ResetTimer()
	var s Mor
	for i := 0; i < b.N; i++ {
		h, _ := c.Compose(Mor(i&255), Mor((i>>8)&255))
		s += h
	}
	_ = s
}
