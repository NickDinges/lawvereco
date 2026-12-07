<?php
// Copyright (c) 2026 Nick Dinges
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/**
 * Core: finite categories, functors, natural transformations.
 *
 * Objects and morphisms are integers (IDs). A finished category is stored in ONE
 * packed PHP array (consecutive integer keys → compact, contiguous storage):
 *
 *   [src; m] [dst; m] [ident; n] [perm; m] [table; 3*cap]
 *
 * Convention: compose(g, f) = g ∘ f ("first f, then g"), requires dst(f) == src(g).
 */

declare(strict_types=1);

namespace Lawvereco;

final class CategoryException extends \RuntimeException
{
    public function __construct(public readonly string $kind, string $detail = '')
    {
        parent::__construct('lawvereco: ' . $kind . ($detail !== '' ? ' ' . $detail : ''));
    }
}

final class Category
{
    public const EMPTY = 0xFFFFFFFF;

    /** @var int[] */
    private array $buf;

    private function __construct(private int $n, private int $m, private int $mask)
    {
    }

    /** @internal */
    public static function fromParts(int $n, array $src, array $dst, array $ident, array $comps): self
    {
        $m = count($src);
        if (count($dst) !== $m || count($ident) !== $n) {
            throw new CategoryException('mismatch');
        }
        for ($i = 0; $i < $m; $i++) {
            if ($src[$i] >= $n || $dst[$i] >= $n) {
                throw new CategoryException('out of range');
            }
        }
        foreach ($ident as $a => $i) {
            if ($i >= $m || $src[$i] !== $a || $dst[$i] !== $a) {
                throw new CategoryException('bad identity', (string)$a);
            }
        }
        $cap = 2;
        while ($cap < max(count($comps), 1) * 2) {
            $cap <<= 1;
        }
        $c = new self($n, $m, $cap - 1);
        $perm = range(0, $m - 1);
        if ($m === 0) {
            $perm = [];
        }
        usort($perm, fn($x, $y) => [$src[$x], $dst[$x], $x] <=> [$src[$y], $dst[$y], $y]);
        $buf = array_merge(array_values($src), array_values($dst), array_values($ident), $perm);
        $buf = array_merge($buf, array_fill(0, 3 * $cap, self::EMPTY));
        $c->buf = $buf;
        foreach ($comps as [$g, $f, $h]) {
            $c->insert($g, $f, $h);
        }
        return $c;
    }

    private function tbase(): int
    {
        return 3 * $this->m + $this->n;
    }

    /** Hash without 64-bit overflow (PHP integers are signed). */
    private function slot(int $g, int $f): int
    {
        $h = (($g & 0xFFFF) * 40503 + ($g >> 16) * 2654435 + $f * 65599 + ($f >> 16) * 31) & 0x7FFFFFFF;
        $h ^= $h >> 15;
        $h = ($h * 0x2C1B3C6D) & 0x7FFFFFFF;
        $h ^= $h >> 12;
        return $h & $this->mask;
    }

    private function insert(int $g, int $f, int $h): void
    {
        if ($g >= $this->m || $f >= $this->m || $h >= $this->m) {
            throw new CategoryException('out of range');
        }
        if ($this->dst($f) !== $this->src($g)) {
            throw new CategoryException('not composable', "$g ∘ $f");
        }
        if ($this->src($h) !== $this->src($f) || $this->dst($h) !== $this->dst($g)) {
            throw new CategoryException('bad composite', "$g ∘ $f = $h");
        }
        if ($this->isId($f) || $this->isId($g)) {
            if ($h !== ($this->isId($f) ? $g : $f)) {
                throw new CategoryException('conflict', "$g ∘ $f");
            }
            return;
        }
        $t = $this->tbase();
        for ($i = $this->slot($g, $f); ; $i = ($i + 1) & $this->mask) {
            $k = $t + 3 * $i;
            if ($this->buf[$k] === self::EMPTY) {
                $this->buf[$k] = $g;
                $this->buf[$k + 1] = $f;
                $this->buf[$k + 2] = $h;
                return;
            }
            if ($this->buf[$k] === $g && $this->buf[$k + 1] === $f) {
                if ($this->buf[$k + 2] !== $h) {
                    throw new CategoryException('conflict', "$g ∘ $f");
                }
                return;
            }
        }
    }

    public function objects(): int
    {
        return $this->n;
    }

    public function morphisms(): int
    {
        return $this->m;
    }

    public function src(int $f): int
    {
        return $this->buf[$f];
    }

    public function dst(int $f): int
    {
        return $this->buf[$this->m + $f];
    }

    /** Identity morphism of object $a. */
    public function id(int $a): int
    {
        return $this->buf[2 * $this->m + $a];
    }

    public function isId(int $f): bool
    {
        return $this->id($this->src($f)) === $f;
    }

    /** g ∘ f, or null if not composable / not defined. */
    public function compose(int $g, int $f): ?int
    {
        if ($this->dst($f) !== $this->src($g)) {
            return null;
        }
        if ($this->isId($f)) {
            return $g;
        }
        if ($this->isId($g)) {
            return $f;
        }
        $t = $this->tbase();
        for ($i = $this->slot($g, $f); ; $i = ($i + 1) & $this->mask) {
            $k = $t + 3 * $i;
            if ($this->buf[$k] === $g && $this->buf[$k + 1] === $f) {
                return $this->buf[$k + 2];
            }
            if ($this->buf[$k] === self::EMPTY) {
                return null;
            }
        }
    }

    private function lower(callable $key, int $k, bool $strict): int
    {
        $base = 2 * $this->m + $this->n;
        $lo = 0;
        $hi = $this->m;
        while ($lo < $hi) {
            $mid = ($lo + $hi) >> 1;
            $v = $key($this->buf[$base + $mid]);
            if ($strict ? $v <= $k : $v < $k) {
                $lo = $mid + 1;
            } else {
                $hi = $mid;
            }
        }
        return $lo;
    }

    /** @return int[] Hom(a, b) */
    public function hom(int $a, int $b): array
    {
        $key = fn(int $x): int => ($this->src($x) << 32) | $this->dst($x);
        $k = ($a << 32) | $b;
        $lo = $this->lower($key, $k, false);
        $hi = $this->lower($key, $k, true);
        return array_slice($this->buf, 2 * $this->m + $this->n + $lo, $hi - $lo);
    }

    /** @return int[] all morphisms with source $a */
    public function out(int $a): array
    {
        $key = fn(int $x): int => $this->src($x);
        $lo = $this->lower($key, $a, false);
        $hi = $this->lower($key, $a, true);
        return array_slice($this->buf, 2 * $this->m + $this->n + $lo, $hi - $lo);
    }

    /** Checks completeness of composition and associativity. */
    public function verify(): void
    {
        for ($f = 0; $f < $this->m; $f++) {
            foreach ($this->out($this->dst($f)) as $g) {
                $gf = $this->compose($g, $f) ?? throw new CategoryException('missing composite', "$g ∘ $f");
                foreach ($this->out($this->dst($g)) as $h) {
                    $hg = $this->compose($h, $g) ?? throw new CategoryException('missing composite', "$h ∘ $g");
                    $l = $this->compose($hg, $f);
                    $r = $this->compose($h, $gf);
                    if ($l === null || $r === null) {
                        throw new CategoryException('missing composite');
                    }
                    if ($l !== $r) {
                        throw new CategoryException('not associative', "$h, $g, $f");
                    }
                }
            }
        }
    }

    /** @internal */
    public function composableTriples(): array
    {
        $v = [];
        for ($f = 0; $f < $this->m; $f++) {
            foreach ($this->out($this->dst($f)) as $g) {
                $h = $this->compose($g, $f);
                if ($h !== null) {
                    $v[] = [$g, $f, $h];
                }
            }
        }
        return $v;
    }

    /** Opposite category (arrows reversed, same IDs). */
    public function op(): self
    {
        $comps = [];
        for ($k = $this->tbase(), $e = count($this->buf); $k < $e; $k += 3) {
            if ($this->buf[$k] !== self::EMPTY) {
                $comps[] = [$this->buf[$k + 1], $this->buf[$k], $this->buf[$k + 2]];
            }
        }
        $m = $this->m;
        return self::fromParts($this->n, array_slice($this->buf, $m, $m), array_slice($this->buf, 0, $m),
            array_slice($this->buf, 2 * $m, $this->n), $comps);
    }

    /** C × D. Object (a,b) = a·|Ob D| + b, morphism (f,g) = f·|Mor D| + g. */
    public static function product(self $c, self $d): self
    {
        $nd = $d->n;
        $md = $d->m;
        $src = $dst = $ident = $comps = [];
        for ($f = 0; $f < $c->m; $f++) {
            for ($g = 0; $g < $md; $g++) {
                $src[] = $c->src($f) * $nd + $d->src($g);
                $dst[] = $c->dst($f) * $nd + $d->dst($g);
            }
        }
        for ($a = 0; $a < $c->n; $a++) {
            for ($b = 0; $b < $nd; $b++) {
                $ident[] = $c->id($a) * $md + $d->id($b);
            }
        }
        $pd = $d->composableTriples();
        foreach ($c->composableTriples() as [$g1, $f1, $h1]) {
            foreach ($pd as [$g2, $f2, $h2]) {
                if (($c->isId($f1) && $d->isId($f2)) || ($c->isId($g1) && $d->isId($g2))) {
                    continue;
                }
                $comps[] = [$g1 * $md + $g2, $f1 * $md + $f2, $h1 * $md + $h2];
            }
        }
        return self::fromParts($c->n * $nd, $src, $dst, $ident, $comps);
    }

    /** Linear order [n] = 0 → 1 → … → n-1 (exactly one arrow a → b for a ≤ b). */
    public static function chain(int $n): self
    {
        $b = new Builder();
        for ($i = 0; $i < $n; $i++) {
            $b->object();
        }
        $mor = [];
        for ($a = 0; $a < $n; $a++) {
            $mor[$a][$a] = $b->id($a);
            for ($c = $a + 1; $c < $n; $c++) {
                $mor[$a][$c] = $b->morphism($a, $c);
            }
        }
        for ($a = 0; $a < $n; $a++) {
            for ($x = $a + 1; $x < $n; $x++) {
                for ($y = $x + 1; $y < $n; $y++) {
                    $b->compose($mor[$x][$y], $mor[$a][$x], $mor[$a][$y]);
                }
            }
        }
        return $b->build();
    }
}

/** Builds a category. Every object automatically gets its identity. */
final class Builder
{
    private int $n = 0;
    private array $src = [];
    private array $dst = [];
    private array $ident = [];
    private array $comps = [];

    public function object(): int
    {
        $a = $this->n++;
        $this->ident[] = count($this->src);
        $this->src[] = $a;
        $this->dst[] = $a;
        return $a;
    }

    public function morphism(int $a, int $b): int
    {
        $this->src[] = $a;
        $this->dst[] = $b;
        return count($this->src) - 1;
    }

    /** Records g ∘ f = h. */
    public function compose(int $g, int $f, int $h): self
    {
        $this->comps[] = [$g, $f, $h];
        return $this;
    }

    public function id(int $a): int
    {
        return $this->ident[$a];
    }

    public function build(): Category
    {
        return Category::fromParts($this->n, $this->src, $this->dst, $this->ident, $this->comps);
    }
}

/** Functor F: C → D. Memory: one array [obj; |Ob C|][mor; |Mor C|]. */
final class Functor
{
    private array $map;

    public function __construct(public readonly Category $source, public readonly Category $target,
                                array $obj, array $mor, bool $check = true)
    {
        if (count($obj) !== $source->objects() || count($mor) !== $source->morphisms()) {
            throw new CategoryException('mismatch');
        }
        foreach ($obj as $o) {
            if ($o >= $target->objects()) {
                throw new CategoryException('out of range');
            }
        }
        foreach ($mor as $f) {
            if ($f >= $target->morphisms()) {
                throw new CategoryException('out of range');
            }
        }
        $this->map = array_merge(array_values($obj), array_values($mor));
        if ($check) {
            $this->verify();
        }
    }

    public static function identity(Category $c): self
    {
        return new self($c, $c, $c->objects() ? range(0, $c->objects() - 1) : [],
            $c->morphisms() ? range(0, $c->morphisms() - 1) : [], false);
    }

    /** G ∘ F. */
    public static function compose(self $g, self $f): self
    {
        if ($f->target !== $g->source) {
            throw new CategoryException('mismatch');
        }
        $obj = $mor = [];
        for ($a = 0; $a < $f->source->objects(); $a++) {
            $obj[] = $g->obj($f->obj($a));
        }
        for ($x = 0; $x < $f->source->morphisms(); $x++) {
            $mor[] = $g->mor($f->mor($x));
        }
        return new self($f->source, $g->target, $obj, $mor, false);
    }

    public function obj(int $a): int
    {
        return $this->map[$a];
    }

    public function mor(int $f): int
    {
        return $this->map[$this->source->objects() + $f];
    }

    public function verify(): void
    {
        $c = $this->source;
        $d = $this->target;
        for ($f = 0; $f < $c->morphisms(); $f++) {
            $ff = $this->mor($f);
            if ($d->src($ff) !== $this->obj($c->src($f)) || $d->dst($ff) !== $this->obj($c->dst($f))) {
                throw new CategoryException('functor type', (string)$f);
            }
        }
        for ($a = 0; $a < $c->objects(); $a++) {
            if ($this->mor($c->id($a)) !== $d->id($this->obj($a))) {
                throw new CategoryException('functor identity', (string)$a);
            }
        }
        foreach ($c->composableTriples() as [$g, $f, $h]) {
            if ($d->compose($this->mor($g), $this->mor($f)) !== $this->mor($h)) {
                throw new CategoryException('functor composition', "$g ∘ $f");
            }
        }
    }
}

/** Natural transformation α: F ⇒ G (F, G: C → D). */
final class NatTrans
{
    private array $comp;

    public function __construct(public readonly Functor $source, public readonly Functor $target,
                                array $components, bool $check = true)
    {
        if ($source->source !== $target->source || $source->target !== $target->target
            || count($components) !== $source->source->objects()) {
            throw new CategoryException('mismatch');
        }
        foreach ($components as $x) {
            if ($x >= $source->target->morphisms()) {
                throw new CategoryException('out of range');
            }
        }
        $this->comp = array_values($components);
        if ($check) {
            $this->verify();
        }
    }

    public static function identity(Functor $f): self
    {
        $c = [];
        for ($a = 0; $a < $f->source->objects(); $a++) {
            $c[] = $f->target->id($f->obj($a));
        }
        return new self($f, $f, $c, false);
    }

    /** β · α (α: F ⇒ G, β: G ⇒ H). */
    public static function vertical(self $beta, self $alpha): self
    {
        if ($alpha->target !== $beta->source) {
            throw new CategoryException('mismatch');
        }
        $d = $alpha->source->target;
        $c = [];
        foreach ($alpha->comp as $i => $a) {
            $c[] = $d->compose($beta->comp[$i], $a) ?? throw new CategoryException('missing composite');
        }
        return new self($alpha->source, $beta->target, $c, false);
    }

    public function at(int $a): int
    {
        return $this->comp[$a];
    }

    public function verify(): void
    {
        $f = $this->source;
        $g = $this->target;
        $c = $f->source;
        $d = $f->target;
        for ($a = 0; $a < $c->objects(); $a++) {
            $x = $this->at($a);
            if ($d->src($x) !== $f->obj($a) || $d->dst($x) !== $g->obj($a)) {
                throw new CategoryException('component type', (string)$a);
            }
        }
        for ($m = 0; $m < $c->morphisms(); $m++) {
            $l = $d->compose($g->mor($m), $this->at($c->src($m)));
            $r = $d->compose($this->at($c->dst($m)), $f->mor($m));
            if ($l === null || $l !== $r) {
                throw new CategoryException('naturality', (string)$m);
            }
        }
    }
}
