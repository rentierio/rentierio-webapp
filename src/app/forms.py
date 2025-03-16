from flask_wtf import FlaskForm
from wtforms import StringField, TextAreaField, SelectField, SubmitField
from wtforms.validators import DataRequired
from app.models import User


class CorridorForm(FlaskForm):
    corridor_name = StringField('Corridor Name', validators=[DataRequired()])
    corridor_description = TextAreaField(
        'Description', validators=[DataRequired()])
    corridor_status = SelectField('Status', choices=[('aktivní', 'Aktivní'), (
        'neaktivní', 'Neaktivní'), ('archivován', 'Archivován')], validators=[DataRequired()])
    corridor_responsible_user_id = SelectField(
        'Responsible User', coerce=int, validators=[DataRequired()])
    submit = SubmitField('Submit')

    def __init__(self, *args, **kwargs):
        super(CorridorForm, self).__init__(*args, **kwargs)
        self.corridor_responsible_user_id.choices = [
            (user.id, user.username) for user in User.query.all()]
        

class IssueTapeForm(FlaskForm):
    quantity = StringField('Quantity', validators=[DataRequired()])
    typ = SelectField('Type', choices=[('celofestivalové', 'Celofestivalové'), (
        'jednodenní', 'Jednodenní'), ('typ3', 'Typ 3'), ('typ4', 'Typ 4')], validators=[DataRequired()])
    submit = SubmitField('Issue')
