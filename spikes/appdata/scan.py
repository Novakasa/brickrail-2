"""Find Pybricks hubs, connect to each and print what it reports about itself."""
import asyncio
import struct

from bleak import BleakClient, BleakScanner

PYBRICKS_SERVICE = "c5f50001-8280-46da-89f4-6d8051e4aeef"
CAPABILITIES = "c5f50003-8280-46da-89f4-6d8051e4aeef"
FIRMWARE_REV = "00002a26-0000-1000-8000-00805f9b34fb"
SOFTWARE_REV = "00002a28-0000-1000-8000-00805f9b34fb"
PNP_ID = "00002a50-0000-1000-8000-00805f9b34fb"


async def main():
    found = await BleakScanner.discover(timeout=8, return_adv=True)
    hubs = [
        (d, adv)
        for d, adv in found.values()
        if PYBRICKS_SERVICE in adv.service_uuids
    ]
    if not hubs:
        print("no Pybricks hub advertising")
    for device, adv in hubs:
        print(f"{device.address}  {adv.local_name!r}  rssi {adv.rssi}")
        async with BleakClient(device) as client:
            print("  firmware:", (await client.read_gatt_char(FIRMWARE_REV)).decode())
            print("  profile: ", (await client.read_gatt_char(SOFTWARE_REV)).decode())
            print("  pnp id:  ", (await client.read_gatt_char(PNP_ID)).hex())
            caps = await client.read_gatt_char(CAPABILITIES)
            print("  capabilities raw:", caps.hex())
            max_write, flags, max_program = struct.unpack_from("<HIL", caps)
            print(f"  max write size {max_write}, flags {flags:#x}, max program size {max_program}")
            if len(caps) > 10:
                print("  trailing capability bytes:", caps[10:].hex())
            print("  att mtu:", client.mtu_size)


asyncio.run(main())
