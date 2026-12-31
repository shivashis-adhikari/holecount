"""Makes up the household survey in the example project. No real household is in it.
python3 scripts/make-example.py"""
import csv, pathlib, random

R = random.Random(2082)
AGREE = ["Strongly disagree", "Disagree", "Neither", "Agree", "Strongly agree"]
HAPPY = ["Very dissatisfied", "Dissatisfied", "Neither", "Satisfied", "Very satisfied"]
WHY = ["Too far to walk", "No medicine", "Staff not there", "Staff are rude", "Costs a day's pay", "Nothing kept me"]
SAID = {
    "medicine": ["औषधि सधैं हुनुपर्छ", "औषधि पाइँदैन, बजारबाट किन्नुपर्छ", "बर्खामा पनि औषधि पुगोस्", "निःशुल्क औषधि सबै पाउनुपर्‍यो", "औषधि बिना जानुको के अर्थ"],
    "road": ["बाटो बनाइदिनुपर्‍यो", "खोलामा पुल चाहियो", "धेरै टाढा छ, हिँडेर जान सकिँदैन", "बर्खामा बाटो बन्द हुन्छ, त्यो ठीक गर्नुपर्छ", "माथिल्लो टोलमा गाडी जाने बाटो"],
    "staff": ["कर्मचारी समयमा आउनुपर्छ", "महिला नर्स चाहियो", "डाक्टर भए हुन्थ्यो", "रातमा पनि एक जना कर्मचारी बसोस्", "खाली पद भर्नुपर्छ"],
    "manner": ["राम्रोसँग बोल्नुपर्छ", "गरिबलाई हेप्न भएन", "बिरामीको कुरा सुनिदिनुपर्‍यो"],
    "none": ["थाहा छैन", "केही छैन", "ठीकै छ"],
}
WHO = ["मेरो घरबाट", "हाम्रो टोलका", "बूढाबूढीलाई", "गर्भवती महिलालाई", "बच्चा बिरामी हुँदा", "राति बिरामी पर्दा", "गरिब परिवारलाई", "वर्षाको बेला", "खेतीको बेला", "जाडोमा"]
END = ["गाह्रो छ", "त्यही हो मुख्य कुरा", "धेरै पटक भनिसक्यौं", "नगरपालिकाले सोचिदिनुपर्‍यो", "अरू त ठीकै छ", "छिमेकीले पनि यही भन्छन्", "यो वर्ष झन् गाह्रो भयो", ""]
out = pathlib.Path(__file__).parent.parent / "src-tauri/example/Household survey (invented).csv"
def say(topic):
    text = R.choice(SAID[topic])
    if topic == "none": return text
    if R.random() < .7: text = f"{R.choice(WHO)} {text}"
    if R.random() < .25: text += "। " + R.choice(SAID[R.choice(["medicine", "road", "staff"])])
    return f"{text}। {R.choice(END)}".rstrip("। ")
with open(out, "w", newline="", encoding="utf-8-sig") as f:
    w = csv.writer(f)
    w.writerow(["ID", "Ward", "Gender", "Age", "Minutes on foot to the health post", "Did you go to the health post in the last 12 months?", "How satisfied are you with the health post?"]
               + [f"The health post: {x}" for x in ("It has the medicine I need", "It is open when I need it", "Staff treat me with respect")]
               + [f"What kept you from going? {x}" for x in WHY] + ["What should change first?"])
    for i in range(1, 321):
        ward = R.choice([1, 2, 3, 4])
        woman = R.random() < .56
        walk = max(5, round(R.gauss({1: 25, 2: 45, 3: 70, 4: 150}[ward], 18) / 5) * 5)
        went = R.random() < .85 - walk / 300 + (.08 if woman else 0)
        mood = R.gauss(3.5 - walk / 110 + (.3 if went else -.2), .9)
        scale = lambda shift: min(4, max(0, round(mood + shift + R.gauss(0, .8)) - 1))
        why = [R.random() < p for p in (walk / 220, .42, .27, .2 if woman else .1, .24)]
        topic = R.choices(list(SAID), [32, 8 + walk / 5, 24, 9, 9])[0]
        w.writerow([i, f"Ward {ward}", "Woman" if woman else "Man", R.randint(18, 79), walk, "Yes" if went else "No", HAPPY[scale(0)], AGREE[scale(-.9)], AGREE[scale(-.1)], AGREE[scale(.5)]]
                   + ["Yes" if x else "No" for x in why + [not any(why)]] + [say(topic) if R.random() < .93 else ""])
print("320 households in", out.name)
