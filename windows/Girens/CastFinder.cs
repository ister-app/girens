using Girens.Core;
using Windows.Devices.Enumeration;

namespace Girens;

/// <summary>
/// Looks for Chromecasts, and what else receives Google Cast, on the network.
/// Windows does the looking (its own DNS-SD), so that the firewall has nothing
/// to ask; what is found is handed to the core, which plays on them.
/// </summary>
internal sealed class CastFinder
{
    // The services of DNS-SD, of this kind.
    private const string Selector =
        "System.Devices.AepService.ProtocolId:={4526e8c1-8aac-4153-9b16-55e86ada0e54}"
        + " AND System.Devices.Dnssd.Domain:=\"local\""
        + " AND System.Devices.Dnssd.ServiceName:=\"_googlecast._tcp\"";

    private static readonly string[] Wanted =
    [
        "System.Devices.IpAddress",
        "System.Devices.Dnssd.PortNumber",
        "System.Devices.Dnssd.TextAttributes",
        "System.Devices.Dnssd.InstanceName",
    ];

    private readonly object guard = new();
    /// <summary>The name each one found was handed in under, by what Windows calls it.</summary>
    private readonly Dictionary<string, string> told = [];
    private DeviceWatcher? watcher;

    public void Start()
    {
        lock (guard)
        {
            if (watcher != null) return;
            try
            {
                var made = DeviceInformation.CreateWatcher(Selector, Wanted, DeviceInformationKind.AssociationEndpointService);
                made.Added += (_, found) => Found(found.Id, found.Properties);
                made.Updated += (_, changed) => Found(changed.Id, changed.Properties);
                made.Removed += (_, gone) => Lost(gone.Id);
                made.Start();
                watcher = made;
            }
            catch (Exception)
            {
                // A Windows without it finds none.
            }
        }
    }

    public void Stop()
    {
        lock (guard)
        {
            var made = watcher;
            watcher = null;
            // A next look tells them all again: the core may have forgotten them.
            told.Clear();
            try
            {
                if (made?.Status is DeviceWatcherStatus.Started or DeviceWatcherStatus.EnumerationCompleted) made.Stop();
            }
            catch (Exception)
            {
            }
        }
    }

    private void Found(string id, IReadOnlyDictionary<string, object> about)
    {
        // A change tells only what changed: without an address there is nothing new to hand in.
        if (!about.TryGetValue("System.Devices.IpAddress", out var addresses) || addresses is not string[] hosts) return;
        // The core connects by number: one without a zone to it.
        var host = hosts.FirstOrDefault(address => !address.Contains(':')) ?? hosts.FirstOrDefault(address => !address.Contains('%'));
        if (host == null) return;
        var port = about.TryGetValue("System.Devices.Dnssd.PortNumber", out var number) && number is ushort given ? given : (ushort)8009;
        var name = about.TryGetValue("System.Devices.Dnssd.InstanceName", out var instance) && instance is string named && named.Length > 0 ? named : id;
        string Text(string key) =>
            about.TryGetValue("System.Devices.Dnssd.TextAttributes", out var texts) && texts is string[] lines
                ? lines.FirstOrDefault(line => line.StartsWith(key + "=", StringComparison.Ordinal))?[(key.Length + 1)..] ?? ""
                : "";
        var (shown, model) = (Text("fn"), Text("md"));
        lock (guard)
        {
            if (watcher == null) return;
            told[id] = name;
        }
        _ = Task.Run(async () =>
        {
            try
            {
                await Hub.Bridge.ReceiverFound(name, shown, model, host, port);
            }
            catch (Exception)
            {
            }
        });
    }

    private void Lost(string id)
    {
        string? name;
        lock (guard)
        {
            if (!told.Remove(id, out name)) return;
        }
        _ = Task.Run(async () =>
        {
            try
            {
                await Hub.Bridge.ReceiverLost(name);
            }
            catch (Exception)
            {
            }
        });
    }
}
