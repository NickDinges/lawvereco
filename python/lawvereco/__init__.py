# Copyright (c) 2026 Nick Dinges
#
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

"""lawvereco – minimal category theory, Pareto solver and capacity planning."""

from .category import Builder, Category, CategoryError, Functor, NatTrans
from .plan import NO_RES, Plan, Planner
from .solve import (Candidate, Edge, Fronts, Kpi, Network, NetworkBuilder, Tropical, combine,
                    pareto_insert, pareto_search)

__all__ = [
    "Builder", "Category", "CategoryError", "Functor", "NatTrans",
    "Kpi", "Tropical", "Edge", "Network", "NetworkBuilder", "Fronts", "Candidate",
    "pareto_search", "pareto_insert", "combine",
    "Planner", "Plan", "NO_RES",
]
