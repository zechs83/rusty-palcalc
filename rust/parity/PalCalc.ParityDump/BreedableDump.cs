// breedable <scenarios.json> <out.json>, for
// rust/crates/palcalc-solver/tests/breedable_parity.rs: the engine's BreedableCalculator and
// ParentCombosCalculator, on made-up owned Pals.
//
// Each scenario: { "reversers": bool, "children": ["<pal>", ...],
//   "pals": [ { "pal", "gender", "ivs": [hp, atk, def], "faster": bool, "container", "index" } ] }
// Each answer: { "entries": [...], "notReachable": [...], "combos": [[pairs without and pairs
// with Philanthropist preferred] for each child] }. Owned Pals are given by their place in "pals".
using System.Text.Json;
using PalCalc.Model;
using PalCalc.Solver;
using PalCalc.Solver.PalReference.Properties;
using PalCalc.Solver.ResultPruning;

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
            w.WriteEndObject();
        }
        w.WriteEndArray();
    }
}
