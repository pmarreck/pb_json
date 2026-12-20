module Console exposing (Action(..), Model, State, accept, active, init, update, view)

import Arguments
import Document
import Html exposing (Html, button, code, div, h2, input, label, p, pre, section, span, text, textarea)
import Html.Attributes exposing (attribute, class, disabled, for, id, maxlength, spellcheck, type_, value)
import Html.Events exposing (on, onClick, onInput, onSubmit)
import Json.Decode as Decode
import Json.Encode as Encode
import Protocol exposing (Execution, Reply(..))


type State
    = Idle
    | Reading Int
    | Running Int
    | Completed Execution
    | Canceled
    | Problem String


type alias Model =
    { args : String, stdin : String, state : State }


type Action
    = EditArgs String
    | EditInput String
    | Pick
    | Run
    | Example String
    | Stop
    | Reset


init : String -> Model
init source =
    { args = "inspect", stdin = source, state = Idle }


active : Model -> Maybe Int
active model =
    case model.state of
        Running job ->
            Just job

        Reading job ->
            Just job

        _ ->
            Nothing


accept : Reply -> Model -> Model
accept reply model =
    case ( model.state, reply ) of
        ( Running _, Finished result ) ->
            { model | state = Completed result }

        ( Reading _, Loaded source ) ->
            { model | stdin = source, state = Idle }

        ( _, Failed message ) ->
            { model | state = Problem message }

        _ ->
            { model | state = Problem "Unexpected command response." }


update : Int -> String -> Action -> Model -> ( Model, Encode.Value )
update job initial action model =
    let
        send : String -> Model -> Encode.Value
        send tag next =
            Encode.object
                [ ( "id", Encode.int job )
                , ( "tag", Encode.string tag )
                , ( "text", Encode.string next.stdin )
                ]

        edit : Model -> ( Model, Encode.Value )
        edit next =
            ( next, send "cancel" next )
    in
    case action of
        EditArgs args ->
            edit { model | args = args, state = Idle }

        EditInput source ->
            edit { model | stdin = source, state = Idle }

        Pick ->
            ( { model | state = Reading job }, send "file" model )

        Stop ->
            edit { model | state = Canceled }

        Reset ->
            edit (init initial)

        Example args ->
            update job initial Run { model | args = args }

        Run ->
            if String.length model.stdin > Document.limit || Document.size model.stdin > Document.limit then
                edit { model | state = Problem "Input exceeds 16 KiB. Shorten it or use the local CLI." }

            else
                case Arguments.parse model.args of
                    Err reason ->
                        edit { model | state = Problem reason }

                    Ok args ->
                        ( { model | state = Running job }
                        , Encode.object
                            [ ( "id", Encode.int job )
                            , ( "tag", Encode.string "command" )
                            , ( "args", Encode.list Encode.string args )
                            , ( "text", Encode.string model.stdin )
                            ]
                        )


outcome : State -> Html Action
outcome state =
    let
        note : String -> String -> Html Action
        note kind message =
            span [ attribute "data-state" kind ] [ text message ]
    in
    case state of
        Idle ->
            note "idle" "Ready to run."

        Reading _ ->
            note "pending" "Reading file…"

        Running _ ->
            note "pending" "Running…"

        Canceled ->
            note "idle" "Canceled."

        Problem reason ->
            note "error" reason

        Completed result ->
            div []
                [ note
                    (if result.status == 0 then
                        "exact"

                     else
                        "error"
                    )
                    ("Exit "
                        ++ String.fromInt result.status
                        ++ (if result.binary then
                                " · hex bytes"

                            else
                                ""
                           )
                    )
                , pre [ id "stdout" ] [ text result.stdout ]
                , pre [ id "stderr" ] [ text result.stderr ]
                ]


view : Model -> Html Action
view model =
    let
        busy : Bool
        busy =
            active model /= Nothing

        example : String -> String -> Html Action
        example name args =
            button [ type_ "button", onClick (Example args) ] [ text name ]
    in
    section [ id "command", attribute "aria-label" "WebAssembly command" ]
        [ h2 [] [ text "Run pb-json" ]
        , p [] [ text "Edit the arguments and standard input. Enter runs the full command locally in WASI. Quote arguments containing spaces. No shell expansion." ]
        , Html.form [ onSubmit Run ]
            [ label [ for "args" ] [ text "Arguments" ]
            , div [ class "invocation" ]
                [ code [] [ text "pb-json" ]
                , input [ id "args", value model.args, onInput EditArgs, spellcheck False, maxlength 2048, attribute "autocomplete" "off", attribute "autocapitalize" "off" ] []
                , button [ id "run", disabled busy, type_ "submit" ] [ text "Run" ]
                ]
            , div [ class "buttons" ]
                [ example "Help" "--help"
                , example "Validate" "validate"
                , example "Extract bytes" "extract --pointer /binary config.pb.json"
                , button [ type_ "button", onClick Reset ] [ text "Reset command" ]
                , button [ type_ "button", id "stop", disabled (not busy), onClick Stop ] [ text "Cancel" ]
                ]
            , div [ class "io" ]
                [ div []
                    [ label [ for "stdin" ] [ text "Standard input" ]
                    , textarea [ id "stdin", value model.stdin, onInput EditInput, spellcheck False, attribute "autocapitalize" "off" ] []
                    , label [ for "upload" ] [ text "Load UTF-8 text up to 16 KiB" ]
                    , input [ id "upload", type_ "file", on "change" (Decode.succeed Pick) ] []
                    ]
                , div []
                    [ span [] [ text "Result" ]
                    , div [ id "result", attribute "role" "status" ] [ outcome model.state ]
                    ]
                ]
            ]
        , p [ class "files" ]
            [ text "Use input.json, input.jsonl or input.ndjson for this text, or try the bundled config.json and config.pb.json. Files stay in memory. Editing text normalizes line endings to LF. Output is limited to 256 KiB and each worker to five seconds." ]
        ]
