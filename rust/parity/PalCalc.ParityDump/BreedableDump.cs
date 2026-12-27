// breedable <scenarios.json> <out.json>, for
// rust/crates/palcalc-solver/tests/breedable_parity.rs and
// rust/crates/palcalc-app/tests/combos_parity.rs: the engine's BreedableCalculator and
// ParentCombosCalculator, on made-up owned Pals.
//
// Each scenario: { "reversers": bool, "children": ["<pal>", ...],
//   "pals": [ { "pal", "gender", "ivs": [hp, atk, def], "faster": bool, "container", "index" } ] }
// Each answer: { "entries": [...], "notReachable": [...], "combos": [[pairs without and pairs
// with Philanthropist preferred] for each child], "sorted": [[Combos By Child's groups] for
// each sort, for each child] }. Owned Pals are given by their place in "pals".
using System.Text.Json;
using PalCalc.Model;
using PalCalc.Solver;
using PalCalc.Solver.PalReference.Properties;
using PalCalc.Solver.ResultPruning;
using System.Globalization;

static class BreedableDump
{
    public static void Write(Utf8JsonWriter w, string scenariosPath)
    {
        var db = PalDB.LoadEmbedded();
        var breedingDB = PalBreedingDB.LoadEmbedded(db);
        var philanthropist = db.PassiveSkills.First(p => p.TrackedEffects.Any(e => e.InternalName == PassiveSkillEffect.BreedSpeed));

        using var scenarios = JsonDocument.Parse(File.ReadAllBytes(scenariosPath));
        w.WriteStartArray();
        foreach (var s in scenarios.RootElement.EnumerateArray())
        {
            var pals = s.GetProperty("pals").EnumerateArray().Select(p => new PalInstance
            {
                Pal = p.GetProperty("pal").GetString()!.InternalToPal(db),
                Gender = Enum.Parse<PalGender>(p.GetProperty("gender").GetString()!),
                IV_HP = p.GetProperty("ivs")[0].GetInt32(),
                IV_Shot = p.GetProperty("ivs")[1].GetInt32(),
                IV_Defense = p.GetProperty("ivs")[2].GetInt32(),
                PassiveSkills = p.GetProperty("faster").GetBoolean() ? [philanthropist] : [],
                ActiveSkills = [],
                EquippedActiveSkills = [],
                Location = new PalLocation
                {
                    ContainerId = p.GetProperty("container").GetString()!,
                    Type = LocationType.Palbox,
                    Index = p.GetProperty("index").GetInt32(),
                },
            }).ToList();
            int? Place(PalInstance? pal) => pal == null ? null : pals.FindIndex(p => ReferenceEquals(p, pal));

            var settings = new BreedingSolverSettings(
                db, breedingDB, GameSettings.Defaults, pals, ResultPruningPolicy.Default,
                maxBreedingSteps: 10, maxSolverIterations: 10, maxWildPals: 0, allowedWildPals: [], bannedBredPals: [],
                maxInputIrrelevantPassives: 4, maxBredIrrelevantPassives: 4, maxEffort: TimeSpan.MaxValue, maxThreads: 1,
                maxSurgeryCost: 0, allowedSurgeryPassives: [], skipSurgeryPassivesDuringSearch: false,
                useGenderReversers: s.GetProperty("reversers").GetBoolean(),
                specialCakePolicy: SpecialCakePolicy.Never, trainPals: false
            );
            var result = new BreedableCalculator(settings).Calculate();

            void Pair(BreedingResult? source, PalInstance? parent1, PalInstance? parent2)
            {
                w.WriteStringValue(source?.Parent1.Pal.InternalName);
                w.WriteStringValue(source?.Parent2.Pal.InternalName);
                foreach (var parent in new[] { parent1, parent2 })
                    if (Place(parent) is int i) w.WriteNumberValue(i); else w.WriteNullValue();
            }
            void IVs(IV_Set? ivs)
            {
                if (ivs is not IV_Set set) { w.WriteNullValue(); return; }
                w.WriteStartArray();
                foreach (var iv in new[] { set.HP, set.Attack, set.Defense })
                {
                    w.WriteNumberValue(iv.Min);
                    w.WriteNumberValue(iv.Max);
                }
                w.WriteEndArray();
            }

            w.WriteStartObject();
            w.WriteStartArray("entries");
            foreach (var e in result.Entries)
            {
                w.WriteStartArray();
                w.WriteStringValue(e.Pal.InternalName);
                w.WriteNumberValue(e.Tier);
                Pair(e.Source, e.Parent1Instance, e.Parent2Instance);
                if (Place(e.OwnedInstance) is int i) w.WriteNumberValue(i); else w.WriteNullValue();
                IVs(e.IVs);
                w.WriteBooleanValue(e.BothGendersAvailable);
                w.WriteEndArray();
            }
            w.WriteEndArray();
            w.WriteStartArray("notReachable");
            foreach (var p in result.NotReachable) w.WriteStringValue(p.InternalName);
            w.WriteEndArray();

            var combos = new ParentCombosCalculator(settings);
            w.WriteStartArray("combos");
            foreach (var child in s.GetProperty("children").EnumerateArray())
            {
                w.WriteStartArray();
                foreach (var preferBreedSpeed in new[] { false, true })
                {
                    w.WriteStartArray();
                    foreach (var c in combos.Calculate(child.GetString()!.InternalToPal(db), result, preferBreedSpeed).Combos)
                    {
                        w.WriteStartArray();
                        Pair(c.Source, c.Parent1Instance, c.Parent2Instance);
                        w.WriteStringValue(c.Parent1Gender.ToString());
                        w.WriteStringValue(c.Parent1Availability.ToString());
                        w.WriteStringValue(c.Parent2Availability.ToString());
                        IVs(c.IVs);
                        w.WriteNumberValue(c.NumBreedSpeedParents);
                        w.WriteEndArray();
                    }
                    w.WriteEndArray();
                }
                w.WriteEndArray();
            }
            w.WriteEndArray();

            w.WriteStartArray("sorted");
            foreach (var child in s.GetProperty("children").EnumerateArray())
            {
                w.WriteStartArray();
                foreach (var sort in Enum.GetValues<ParentComboSort>())
                    WriteGroups(w, combos.Calculate(child.GetString()!.InternalToPal(db), result, sort == ParentComboSort.MostPhilanthropist), sort);
                w.WriteEndArray();
            }
            w.WriteEndArray();
            w.WriteEndObject();
        }
        w.WriteEndArray();
    }

    // The rest is copied from PalCalc.UI's ParentCombosToolViewModel (a WPF project, so it
    // can't be used here), with its cards cut down to what decides their order and texts.
    enum ParentComboSort { HighestIVs, AToZ, ZToA, HighestHP, HighestAttack, HighestDefense, MostPhilanthropist }

    record Parent(string Name, PalInstance? Instance, PalGender RequiredGender, ParentAvailability Availability)
    {
        public bool NeedsReverser => Instance != null && !Instance.Gender.HasFlag(RequiredGender);
        public bool BreedSpeed => Instance?.PassiveSkills.Any(p => p.TrackedEffects.Any(e => e.InternalName == PassiveSkillEffect.BreedSpeed)) == true;
    }

    record Card(ParentCombo Combo, Parent Parent1, Parent Parent2)
    {
        public IV_Set? SortIVs { get; } = Combo.IVs ?? (
            (Combo.Parent1Instance ?? Combo.Parent2Instance) is PalInstance owned ? BreedableCalculator.ExactIVs(owned) : null
        );
    }

    static void WriteGroups(Utf8JsonWriter w, ParentCombosResult result, ParentComboSort sort)
    {
        CultureInfo.CurrentCulture = CultureInfo.GetCultureInfo("en-US");

        Card ToCard(ParentCombo combo)
        {
            Parent Make(Pal pal, PalInstance? instance, ParentAvailability availability, PalGender gender) =>
                new(pal.LocalizedNames.GetValueOrElse("en", pal.Name), instance, gender, availability);

            var parent1 = Make(combo.Source.Parent1.Pal, combo.Parent1Instance, combo.Parent1Availability, combo.Parent1Gender);
            var parent2 = Make(combo.Source.Parent2.Pal, combo.Parent2Instance, combo.Parent2Availability, combo.Parent1Gender.OppositeGender());
            return string.Compare(parent1.Name, parent2.Name, StringComparison.CurrentCultureIgnoreCase) <= 0
                ? new(combo, parent1, parent2)
                : new(combo, parent2, parent1);
        }

        void WriteParent(Parent p)
        {
            w.WriteStartArray();
            w.WriteStringValue(p.Name);
            w.WriteStringValue(p.Availability switch
            {
                ParentAvailability.Breedable => "Can be bred",
                ParentAvailability.CatchOnly => "Catch only",
                ParentAvailability.NotBreedable => "Not breedable from your Pals",
                _ => "",
            });
            w.WriteStringValue(p.Instance == null ? null : $"{p.Instance.IV_HP}/{p.Instance.IV_Shot}/{p.Instance.IV_Defense}");
            w.WriteBooleanValue(p.NeedsReverser);
            w.WriteBooleanValue(p.BreedSpeed);
            w.WriteEndArray();
        }

        static string Range(IV_Value iv) => iv.Min == iv.Max ? $"{iv.Min}" : $"{iv.Min}–{iv.Max}";

        w.WriteStartArray();
        foreach (var group in result.Combos.Select(ToCard).GroupBy(c => c.Combo.NumOwnedParents).OrderByDescending(g => g.Key))
        {
            var cards = Sorted(group, sort).ToList();
            w.WriteStartArray();
            w.WriteStringValue(group.Key switch
            {
                2 => $"Ready Now ({cards.Count})",
                1 => $"Breed or Catch One First ({cards.Count})",
                _ => $"Neither Parent Owned ({cards.Count})",
            });
            w.WriteStartArray();
            foreach (var card in cards)
            {
                w.WriteStartArray();
                w.WriteStartArray();
                WriteParent(card.Parent1);
                WriteParent(card.Parent2);
                w.WriteEndArray();
                w.WriteStringValue(card.Combo.IVs is IV_Set ivs ? $"{Range(ivs.HP)}/{Range(ivs.Attack)}/{Range(ivs.Defense)}" : null);
                w.WriteEndArray();
            }
            w.WriteEndArray();
            w.WriteEndArray();
        }
        w.WriteEndArray();
    }

    static IEnumerable<Card> Sorted(IEnumerable<Card> cards, ParentComboSort sort)
    {
        var byName = StringComparer.CurrentCultureIgnoreCase;
        string Name(Card c) => c.Parent1.Name + " + " + c.Parent2.Name;

        static double Middle(IV_Value iv) => (iv.Min + iv.Max) / 2.0;
        static double Average(IV_Set? ivs) =>
            ivs is IV_Set s ? (Middle(s.HP) + Middle(s.Attack) + Middle(s.Defense)) / 3 : -1;
        static double Stat(IV_Set? ivs, Func<IV_Set, IV_Value> stat) =>
            ivs is IV_Set s ? Middle(stat(s)) : -1;

        var sorted = sort switch
        {
            ParentComboSort.AToZ => cards.OrderBy(Name, byName),
            ParentComboSort.ZToA => cards.OrderByDescending(Name, byName),
            ParentComboSort.HighestHP => cards.OrderByDescending(c => Stat(c.SortIVs, s => s.HP)).ThenByDescending(c => Average(c.SortIVs)),
            ParentComboSort.HighestAttack => cards.OrderByDescending(c => Stat(c.SortIVs, s => s.Attack)).ThenByDescending(c => Average(c.SortIVs)),
            ParentComboSort.HighestDefense => cards.OrderByDescending(c => Stat(c.SortIVs, s => s.Defense)).ThenByDescending(c => Average(c.SortIVs)),
            ParentComboSort.MostPhilanthropist => cards.OrderByDescending(c => c.Combo.NumBreedSpeedParents).ThenByDescending(c => Average(c.SortIVs)),
            _ => cards.OrderByDescending(c => Average(c.SortIVs)),
        };

        return sort is ParentComboSort.AToZ or ParentComboSort.ZToA ? sorted : sorted.ThenBy(Name, byName);
    }
}
