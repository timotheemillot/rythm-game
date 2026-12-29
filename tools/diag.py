import json,os,pathlib,subprocess,sys
g=os.path.abspath(sys.argv[1])
subprocess.run(["powershell","-Command","(Get-CimInstance Win32_Processor).Name; (Get-CimInstance Win32_Processor).NumberOfLogicalProcessors; Get-Process | sort CPU -desc | select -first 8 Name,CPU"])
for n,s,e in [("base",{},{}),("noprio",{},{"RG_NOPRIO":"1"}),("vsync",{"vsync":True},{}),("base2",{},{})]:
    d=pathlib.Path("d-"+n).resolve(); d.mkdir(); (d/"reglages.json").write_text(json.dumps(s))
    subprocess.run([g,"--bench","precision","0","0"],env={**os.environ,**e,"RYTHM_GAME_DATA":str(d)},timeout=120)
    m=json.loads((d/"mesures.jsonl").read_text("utf-8"))
    print("DIAG",n,{k:v for k,v in m.items() if any(w in k for w in("image","ecran","envoi"))},flush=True)
