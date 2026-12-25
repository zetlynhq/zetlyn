"""80 made-up documents with known answers, for the local-model benchmark. Nothing real: names,
companies, IBANs (valid format, invented), amounts and dates are generated. Writes docs/*.txt and
truth.json (label, sender, amount, currency, due, iban; None where the document has none)."""
import json, os, random
random.seed(7)
here = os.path.dirname(os.path.abspath(__file__))
docs = os.path.join(here, "docs"); os.makedirs(docs, exist_ok=True)
MONTHS_DE = ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"]
MONTHS_EN = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"]
firms = ["Stadtwerke Lindau GmbH", "Kanzlei Berger & Roth", "Druckerei Fehrmann", "Telekabel Nord AG", "Praxis Dr. Albers", "Hausverwaltung Kessler", "Bürobedarf Hahn KG", "Nordlicht Versicherung AG", "Cloudhost Europe B.V.", "Autohaus Seidel", "Steuerbüro Wiegand", "Gartenbau Lenz"]
people = ["Jonas Weber", "Mia Krause", "Lena Vogt", "Tom Becker", "Sara Lindqvist", "Paul Neumann"]
def iban():
    # A made-up German IBAN with correct check digits (ISO 13616: mod 97), so a check passes.
    bban = "".join(str(random.randint(0, 9)) for _ in range(18))
    check = 98 - int(bban + "131400") % 97
    return f"DE{check:02d}{bban}"
def spaced(i):
    return " ".join(i[k:k + 4] for k in range(0, len(i), 4))
def amount():
    return round(random.choice([19.9, 49, 89, 129.5, 240, 1234.56, 3480, 75.2, 610.4, 15.99]) * random.choice([1, 1, 1.1]), 2)
def de_money(a):
    s = f"{a:,.2f}"
    return s.replace(",", "X").replace(".", ",").replace("X", ".")
def day(m, d, y=2027):
    return f"{y:04d}-{m:02d}-{d:02d}"
out = []
def add(name, text, label, sender=None, amount=None, currency=None, due=None, iban_=None, lang="de"):
    open(os.path.join(docs, name), "w").write(text)
    out.append({"file": name, "label": label, "sender": sender, "amount": amount, "currency": currency, "due": due, "iban": iban_, "lang": lang})
n = 0
# 1. Invoices, German: varied date forms, sometimes two dates, sometimes no due date.
for i in range(22):
    n += 1; f = random.choice(firms); a = amount(); ib = iban(); m = random.randint(1, 6); d = random.randint(1, 28)
    form = i % 6
    inv_date = f"{random.randint(1,28):02d}.12.2026"
    if form == 0: due_txt, due = f"Zahlbar bis {d:02d}.{m:02d}.2027.", day(m, d)
    elif form == 1: due_txt, due = f"Bitte überweisen Sie den Betrag bis zum {d}. {MONTHS_DE[m-1]} 2027.", day(m, d)
    elif form == 2: due_txt, due = "Zahlbar innerhalb von 14 Tagen ohne Abzug.", None
    elif form == 3: due_txt, due = f"Fälligkeit: {d:02d}.{m:02d}.2027 (bei Zahlung bis {max(1,d-7):02d}.{m:02d}.2027 2 % Skonto)", day(m, d)
    elif form == 4: due_txt, due = "Der Betrag wird von Ihrem Konto abgebucht.", None
    else: due_txt, due = f"Fällig am {d:02d}.{m:02d}.27", day(m, d)
    show_iban = form != 4
    text = f"""{f}
Rechnung Nr. {random.randint(1000,99999)}
Rechnungsdatum: {inv_date}

Sehr geehrte Damen und Herren,
für die erbrachten Leistungen berechnen wir Ihnen:

Leistung im Dezember 2026          {de_money(round(a/1.19,2))} €
zzgl. 19 % MwSt.                   {de_money(round(a - a/1.19,2))} €
Gesamtbetrag                       {de_money(a)} €

{due_txt}
{"Bankverbindung: IBAN " + spaced(ib) + ", BIC GENODEF1XXX" if show_iban else "Kein Handlungsbedarf."}

Mit freundlichen Grüßen
{f}
"""
    add(f"{n:02d}-rechnung.txt", text, "invoice", f, a, "EUR", due, ib if show_iban else None)
# 2. Invoices, English.
for i in range(8):
    n += 1; f = random.choice(["Northwind Software Ltd", "Acme Cloud Inc.", "Blue Harbor Design LLC", "Pixel Forge Studio"]); a = amount(); ib = iban(); m = random.randint(1, 6); d = random.randint(1, 28)
    has_due = i % 4 != 3
    due_txt = f"Payment due by {MONTHS_EN[m-1]} {d}, 2027." if has_due else "Payable upon receipt."
    text = f"""{f}
INVOICE #{random.randint(100,999)}-{random.randint(1000,9999)}
Date: December {random.randint(1,28)}, 2026

Bill to: Bunte Perle GmbH

Consulting services, December 2026 ......... EUR {a:,.2f}
Total due: EUR {a:,.2f}

{due_txt}
Bank: IBAN {spaced(ib)}

Thank you for your business.
"""
    add(f"{n:02d}-invoice.txt", text, "invoice", f, a, "EUR", day(m, d) if has_due else None, ib, "en")
# 3. Reminders (Mahnung).
for i in range(8):
    n += 1; f = random.choice(firms); a = amount(); ib = iban(); m = random.randint(1, 3); d = random.randint(1, 28)
    text = f"""{f}
Zahlungserinnerung

Sehr geehrter Kunde,
unsere Rechnung vom {random.randint(1,28):02d}.11.2026 über {de_money(a)} € ist leider noch offen.
Bitte begleichen Sie den Betrag bis spätestens {d:02d}.{m:02d}.2027 auf das Konto
IBAN {spaced(ib)}.
Sollten Sie bereits gezahlt haben, betrachten Sie dieses Schreiben als gegenstandslos.

Mit freundlichen Grüßen
Buchhaltung
"""
    add(f"{n:02d}-mahnung.txt", text, "reminder", f, a, "EUR", day(m, d), ib)
# 4. Shipping notices: no amount to pay, sometimes a delivery date.
for i in range(8):
    n += 1; f = random.choice(["DHL Paket", "Hermes", "DPD", "Amazon"]); m = 1; d = random.randint(2, 20)
    has = i % 2 == 0
    text = f"""{f}: Ihre Sendung ist unterwegs
Sendungsnummer {random.randint(10**11, 10**12)}
{"Voraussichtliche Zustellung: " + str(d) + ". Januar 2027" if has else "Wir informieren Sie, sobald die Sendung zugestellt wird."}
Bestellwert: {de_money(amount())} € (bereits bezahlt)
"""
    add(f"{n:02d}-versand.txt", text, "shipping", f, None, None, None, None)
# 5. Contracts / subscriptions with an end or notice date.
for i in range(8):
    n += 1; f = random.choice(["Nordlicht Versicherung AG", "FitPark Studios", "Telekabel Nord AG", "Streamly GmbH"]); m = random.randint(3, 12); d = random.randint(1, 28)
    text = f"""{f}
Ihr Vertrag Nr. {random.randint(10000,99999)}

Ihr Vertrag verlängert sich automatisch um 12 Monate, wenn Sie nicht bis zum {d:02d}.{m:02d}.2027 kündigen.
Der Monatsbeitrag beträgt ab dem nächsten Jahr {de_money(amount())} €.
"""
    add(f"{n:02d}-vertrag.txt", text, "contract", f, None, None, None, None)
# 6. Newsletters: no dates that matter.
for i in range(8):
    n += 1; f = random.choice(["Heise Newsletter", "Gründerszene Weekly", "Rust Weekly", "AI Digest"])
    text = f"""{f} – Ausgabe {random.randint(10,99)}
Die Themen dieser Woche: neue Sprachmodelle, ein Interview mit einer Gründerin, und 5 Tools für bessere Produktivität.
Am {random.randint(1,28)}. Januar findet unser Webinar statt.
Abmelden: hier klicken.
"""
    add(f"{n:02d}-newsletter.txt", text, "newsletter", f, None, None, None, None)
# 7. Personal mails.
for i in range(10):
    n += 1; p = random.choice(people)
    place = ["beim Italiener", "im neuen Thai-Laden", "bei uns im Garten", "in der Altstadt", "am See", "bei dir um die Ecke", "im Biergarten", "beim Griechen", "im Café Linde", "auf dem Markt"][i]
    topic = ["deine neue Wohnung", "den Urlaub", "die Kinder", "deinen neuen Job", "das Konzert", "die Hochzeit", "dein Fahrrad", "das Buch", "den Umzug", "die Katze"][i]
    text = f"""Hallo!
Wie geht's dir? Wir haben uns ja ewig nicht gesehen, und ich will alles über {topic} hören. Hast du Lust, bald mal wieder {place} zu essen?
Sag Bescheid, wann es dir passt. Grüße an die Familie!
{p}
"""
    add(f"{n:02d}-privat.txt", text, "personal", p, None, None, None, None)
# 8. Appointments.
for i in range(8):
    n += 1; f = random.choice(["Praxis Dr. Albers", "Zahnarztpraxis Kühn", "Bürgeramt Lindau", "Autohaus Seidel"]); m = 1; d = random.randint(5, 28)
    text = f"""{f}
Terminbestätigung

Ihr Termin am {d:02d}.{m:02d}.2027 um {random.choice(['08:30','10:15','14:00','16:45'])} Uhr ist bestätigt.
Bitte bringen Sie Ihre Versichertenkarte mit.
"""
    add(f"{n:02d}-termin.txt", text, "appointment", f, None, None, None, None)
json.dump(out, open(os.path.join(here, "truth.json"), "w"), indent=1, ensure_ascii=False)
from collections import Counter
print(len(out), "documents", dict(Counter(o["label"] for o in out)), "with due", sum(1 for o in out if o["due"]), "without due among invoices/reminders", sum(1 for o in out if o["label"] in ("invoice","reminder") and not o["due"]))